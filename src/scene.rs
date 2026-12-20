use crate::*;
pub(crate) fn parse_color(hex: &[u8], short: bool) -> Option<u32> {
    let digits = hex.strip_prefix(b"#")?;
    let abbreviated = match digits.len() {
        6 => false,
        3 if short => true,
        _ => return None,
    };
    let number = digits.iter().try_fold(0, |n, &byte| {
        char::from(byte).to_digit(16).map(|d| n * 16 + d)
    })?;
    if !abbreviated {
        Some(number)
    } else {
        // Duplicate each nibble, so #abc becomes #aabbcc.
        Some((((number & 0xf00) << 8) | ((number & 0xf0) << 4) | (number & 15)) * 17)
    }
}

unsafe fn color_string(hex: *mut i8, short: bool) -> Option<u32> {
    if hex.is_null() {
        return None;
    }
    // SAFETY: the ABI requires a terminated color name for the duration of the call.
    parse_color(unsafe { std::ffi::CStr::from_ptr(hex) }.to_bytes(), short)
}

#[no_mangle]
pub unsafe extern "C" fn color(hex: *mut i8, fallback: u32) -> u32 {
    color_string(hex, true).unwrap_or(fallback)
}

#[no_mangle]
pub unsafe extern "C" fn valid_color(hex: *mut i8) -> bool {
    color_string(hex, false).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn material(lib: Library, name: *mut i8, fallback: u32) -> u32 {
    return color(
        text(
            get(get(lib.data, c"materials".as_ptr().cast_mut()), name),
            c"color".as_ptr().cast_mut(),
        ),
        fallback,
    );
}

pub(crate) fn catalog_definition<'a>(library: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    if !item.field(c"catalogId").is_null() {
        return library.field(c"items").field(item.text(c"catalogId"));
    }
    let styles = library.field(c"styles");
    let style = styles.find_id(item.text(c"style"));
    let kind = item.text(c"kind");
    if !style.is_null() && (kind.is_empty() || style.is(c"kind", kind)) {
        return style;
    }
    styles.at(match kind.to_bytes() {
        b"window" => 1,
        b"opening" => 2,
        _ => 0,
    })
}

/// # Safety
/// Both nodes are null or readable. The result belongs to the library.
#[no_mangle]
pub unsafe extern "C" fn definition(lib: Library, o: *mut Json) -> *mut Json {
    unsafe { catalog_definition(PlanRef::from_raw(lib.data), PlanRef::from_raw(o)) }
        .as_ptr()
        .cast_mut()
}

pub(crate) fn footprint_points(p: V, angle: f64, w: f64, d: f64) -> [V; 4] {
    let a = rotate(v(w / 2.0, 0.0), angle);
    let b = rotate(v(0.0, d / 2.0), angle);
    [
        sub(sub(p, a), b),
        sub(add(p, a), b),
        add(add(p, a), b),
        add(sub(p, a), b),
    ]
}

/// Writes the four corners of a rotated rectangle.
///
/// # Safety
/// `corners` must point to four writable, suitably aligned points.
#[no_mangle]
pub unsafe extern "C" fn footprint(p: V, angle: f64, w: f64, d: f64, corners: *mut V) {
    // SAFETY: the caller provides four writable corners.
    unsafe {
        corners
            .cast::<[V; 4]>()
            .write(footprint_points(p, angle, w, d))
    };
}

/// A variant can override either the mesh, the 2D symbol, or both.
/// Conditions compare scalar payloads with no string or bool coercion.
pub(crate) fn catalog_variant<'a>(definition: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    let props = item.field(c"props");
    if props.is_null() {
        return definition;
    }
    let defaults = definition.field(c"defaultProps");
    definition
        .field(c"variants")
        .children()
        .find(|variant| {
            variant.field(c"when").children().all(|expected| {
                let Some(key) = expected.key() else {
                    return false;
                };
                let mut actual = props.field(key);
                if actual.is_null() {
                    actual = defaults.field(key);
                }
                !actual.is_null()
                    && actual.kind() == expected.kind()
                    && actual.as_text() == expected.as_text()
                    && actual.scalar_number() == expected.scalar_number()
            })
        })
        .unwrap_or(definition)
}

/// # Safety
/// Both nodes are null or readable. The result belongs to the definition.
#[no_mangle]
pub unsafe extern "C" fn item_variant(def: *mut Json, o: *mut Json) -> *mut Json {
    unsafe { catalog_variant(PlanRef::from_raw(def), PlanRef::from_raw(o)) }
        .as_ptr()
        .cast_mut()
}

#[derive(Clone, Copy)]
pub(crate) struct SymbolTransform {
    pub(crate) center: V,
    pub(crate) rotation: f64,
    pub(crate) sx: f64,
    pub(crate) sy: f64,
}

impl SymbolTransform {
    pub(crate) fn read(wall: PlanRef<'_>, item: PlanRef<'_>, definition: PlanRef<'_>) -> Self {
        let width = item.num(c"width");
        if wall.is_null() {
            let mirror = if item.flag(c"mirrored") { -1. } else { 1. };
            return Self {
                center: item.xy(),
                rotation: item.num(c"rotation"),
                sx: width / definition.num(c"width").max(0.01) * mirror,
                sy: item.num(c"depth") / definition.num(c"depth").max(0.01),
            };
        }
        let axis = wall.direction();
        let mirror = if item.flag(c"hingeAtB") { -1. } else { 1. };
        let sx = width / definition.field(c"defaults").num(c"width").max(1.) * mirror;
        let sign = if item.flag(c"swingRight") { -1. } else { 1. };
        let sy = sign
            * if item.is(c"kind", c"door") {
                sx.abs()
            } else {
                wall.num(c"thickness") / 6.
            };
        Self {
            center: wall.along(item.num(c"offset")),
            rotation: atan2(axis.y, axis.x),
            sx,
            sy,
        }
    }
}

/// # Safety
/// The optional wall, item and definition must be readable. The four
/// independent output slots must be writable and properly aligned.
#[no_mangle]
pub unsafe extern "C" fn model_symbol(
    w: *mut Json,
    o: *mut Json,
    def: *mut Json,
    center: *mut V,
    rot: *mut f64,
    sx: *mut f64,
    sy: *mut f64,
) {
    if center.is_null() || rot.is_null() || sx.is_null() || sy.is_null() {
        return;
    }
    let symbol = unsafe {
        SymbolTransform::read(
            PlanRef::from_raw(w),
            PlanRef::from_raw(o),
            PlanRef::from_raw(def),
        )
    };
    // SAFETY: all input reads have finished and each output receives one value.
    unsafe {
        center.write(symbol.center);
        rot.write(symbol.rotation);
        sx.write(symbol.sx);
        sy.write(symbol.sy);
    }
}

#[test]
fn symbol_variant_requires_exact_values_and_uses_missing_defaults() {
    let def = json::Owned::from_bytes(
        br#"{"defaultProps":{"open":true},"variants":[
      {"id":"first","when":{"open":true,"size":"2","hand":"L"}},
      {"id":"second","when":{"open":false,"size":2}},
      {"id":"third","when":{"open":true,"size":2}}]}"#,
    )
    .unwrap();
    for (props, expected) in [
        (r#"{}"#, c""),
        (r#"{"props":{"size":"2","hand":"L"}}"#, c"first"),
        (r#"{"props":{"size":2,"open":false}}"#, c"second"),
        (r#"{"props":{"size":2,"hand":"L"}}"#, c"third"),
        (r#"{"props":{"size":2,"open":1}}"#, c""),
        (r#"{"props":{"size":2,"open":null}}"#, c""),
    ] {
        let item = json::Owned::from_bytes(props.as_bytes()).unwrap();
        assert_eq!(catalog_variant(def.view(), item.view()).id(), expected);
    }
}

#[test]
fn symbol_scales_keep_hosted_swing_and_mirroring_distinct() {
    let wall =
        json::Owned::from_bytes(br#"{"a":{"x":7,"y":20},"b":{"x":127,"y":20},"thickness":4.5}"#)
            .unwrap();
    let def =
        json::Owned::from_bytes(br#"{"width":18,"depth":4,"defaults":{"width":24}}"#).unwrap();
    let mut item=json::Owned::from_bytes(br#"{"kind":"door","width":48,"depth":12,"offset":17,"hingeAtB":true,"swingRight":true,"mirrored":true}"#).unwrap();
    let door = SymbolTransform::read(wall.view(), item.view(), def.view());
    assert_eq!(
        (door.center.x, door.center.y, door.sx, door.sy),
        (24., 20., -2., -2.)
    );
    item.edit().set_text(c"kind", c"window");
    let window = SymbolTransform::read(wall.view(), item.view(), def.view());
    assert_eq!((window.sx, window.sy), (-2., -0.75));
    let object = SymbolTransform::read(PlanRef::empty(), item.view(), def.view());
    assert_eq!((object.sx, object.sy), (-48. / 18., 3.));
}

unsafe fn finish(s: *mut Scene, o: *mut Json, slot: *mut i8, fallback: u32) -> u32 {
    return surface_finish(s, o, slot, null_mut::<i8>(), fallback);
}

fn xyz(p: V, h: f64) -> V3 {
    return V3 {
        x: p.x,
        y: h,
        z: p.y,
    };
}

/// Emits one triangle through the scene's triangle sink.
///
/// # Safety
/// `s` must point to a live scene whose `user` context belongs to its
/// `triangle` sink. The sink and context are copied out first, so no Rust
/// reference to the scene is alive while the callback runs, even if the
/// callback reaches the scene through `user`.
unsafe fn tri(s: *mut Scene, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: the caller guarantees `s` is live; both fields are `Copy`.
    let (sink, user) = unsafe { ((*s).triangle, (*s).user) };
    // SAFETY: `user` is the context registered with this sink.
    unsafe { sink.emit(user, a, b, c, rgb) };
}

/// The two triangles that make up quad `a b c d`, in emit order.
pub(crate) fn quad_triangles(a: V3, b: V3, c: V3, d: V3) -> [[V3; 3]; 2] {
    [[a, b, c], [c, d, a]]
}

/// # Safety
/// Same contract as [`tri`].
unsafe fn quad(s: *mut Scene, a: V3, b: V3, c: V3, d: V3, rgb: u32) {
    for [x, y, z] in quad_triangles(a, b, c, d) {
        // SAFETY: forwarded from the caller.
        unsafe { tri(s, x, y, z, rgb) };
    }
}

/// One face of a four-sided prism. `side` marks the face that takes the
/// side color (the edge from corner 2 to corner 3).
#[derive(Clone, Copy)]
struct PrismFace {
    corners: [V3; 4],
    side: bool,
}

/// Faces of a prism over `corners`, from `low` up to a per-corner top
/// height, in emit order: the four walls, then the top, then the bottom.
fn prism_faces(corners: [V; 4], low: f64, high: [f64; 4]) -> [PrismFace; 6] {
    let bottom = corners.map(|p| xyz(p, low));
    let top: [V3; 4] = std::array::from_fn(|i| xyz(corners[i], high[i]));
    let wall = |i: usize| {
        let j = (i + 1) % 4;
        PrismFace {
            corners: [bottom[i], bottom[j], top[j], top[i]],
            side: i == 2,
        }
    };
    [
        wall(0),
        wall(1),
        wall(2),
        wall(3),
        PrismFace {
            corners: top,
            side: false,
        },
        PrismFace {
            corners: [bottom[3], bottom[2], bottom[1], bottom[0]],
            side: false,
        },
    ]
}

/// Emits a closed prism and counts it as one solid for section cuts.
///
/// # Safety
/// Same contract as [`tri`].
unsafe fn prism(s: *mut Scene, corners: [V; 4], low: f64, high: [f64; 4], rgb: u32, side: u32) {
    // SAFETY: the caller guarantees `s` is live. No reference outlives this
    // statement, so later callbacks may touch the scene.
    unsafe {
        if (*s).section_solid {
            (*s).cut_index += 1;
        }
    }
    for face in prism_faces(corners, low, high) {
        let [a, b, c, d] = face.corners;
        // SAFETY: forwarded from the caller.
        unsafe { quad(s, a, b, c, d, if face.side { side } else { rgb }) };
    }
}

/// Emits a box with four corners from `low` to `high`. The corners are
/// taken by value so callbacks can never observe a borrowed buffer.
///
/// # Safety
/// Same contract as [`tri`].
unsafe fn block(s: *mut Scene, corners: [V; 4], low: f64, high: f64, rgb: u32, side: u32) {
    if high <= low {
        return;
    }
    // SAFETY: forwarded from the caller.
    unsafe { prism(s, corners, low, [high; 4], rgb, side) };
}

/// Footprint of a beam of width `w` from `a` to `b`.
fn beam_points(a: V, b: V, w: f64) -> [V; 4] {
    footprint_points(
        mul(add(a, b), 0.5),
        atan2(b.y - a.y, b.x - a.x),
        dist(a, b),
        w,
    )
}

/// # Safety
/// Same contract as [`tri`].
unsafe fn beam(s: *mut Scene, a: V, b: V, w: f64, lo: f64, hi: f64, rgb: u32) {
    // SAFETY: forwarded from the caller.
    unsafe { block(s, beam_points(a, b, w), lo, hi, rgb, rgb) };
}

/// Views `n` caller-owned items as a slice. Null pointers and counts below
/// one give an empty slice.
///
/// # Safety
/// When `n > 0` and `p` is not null, `p` must point to `n` initialized,
/// aligned items that nothing writes for the lifetime `'a`.
unsafe fn view<'a, T>(p: *const T, n: i32) -> &'a [T] {
    match usize::try_from(n) {
        Ok(len) if len > 0 && !p.is_null() => {
            // SAFETY: the caller guarantees `len` readable items at `p`.
            unsafe { std::slice::from_raw_parts(p, len) }
        }
        _ => &[],
    }
}

/// # Safety
/// `f` must be null or live detected faces that outlive `'a`.
unsafe fn face_rooms<'a>(f: *const Faces) -> &'a [Room] {
    if f.is_null() {
        return &[];
    }
    // SAFETY: detection supplies `n` rooms.
    unsafe { view((*f).room, (*f).n) }
}

/// # Safety
/// Same contract as [`face_rooms`].
unsafe fn face_edges<'a>(f: *const Faces) -> &'a [Stretch] {
    if f.is_null() {
        return &[];
    }
    // SAFETY: detection supplies `edges` wall stretches.
    unsafe { view((*f).edge, (*f).edges) }
}

/// # Safety
/// `room` must be live, with `n` corners that outlive `'a`.
unsafe fn room_ring<'a>(room: *const Room) -> &'a [V] {
    // SAFETY: guaranteed by the caller.
    unsafe { view((*room).p, (*room).n) }
}

/// The wall stretch behind one room side. The low bit of `side` holds the
/// walking direction, the rest is the stretch index.
fn side_stretch(edges: &[Stretch], side: i32) -> Option<Stretch> {
    edges.get(usize::try_from(side).ok()? / 2).copied()
}

/// An array returned by a native helper, freed when it goes out of scope.
struct NativeArray<T> {
    items: *mut T,
    n: i32,
}

impl<T> NativeArray<T> {
    /// # Safety
    /// `items` must be null or a heap array of `n` items that this value
    /// now owns, and that can be released with `free`.
    unsafe fn new(items: *mut T, n: i32) -> Self {
        Self { items, n }
    }

    fn as_slice(&self) -> &[T] {
        // SAFETY: `new` requires `n` owned items, alive until drop.
        unsafe { view(self.items, self.n) }
    }
}

impl<T> Drop for NativeArray<T> {
    fn drop(&mut self) {
        // SAFETY: the array is owned and no borrow outlives `self`.
        unsafe { free(self.items.cast::<c_void>()) }
    }
}

/// Corners of a regular polygon, counterclockwise from the X axis.
fn regular_polygon<const N: usize>(center: V, radius: f64) -> [V; N] {
    std::array::from_fn(|j| {
        let angle = (2.0 * std::f64::consts::PI * j as f64) / N as f64;
        add(center, rotate(v(radius, 0.0), angle))
    })
}

/// The first `n` points of a fixed buffer, clamped to the buffer, so a bad
/// count from a clipping helper can never read past the end.
fn ring_prefix(q: &[V], n: i32) -> &[V] {
    &q[..usize::try_from(n).unwrap_or(0).min(q.len())]
}

/// Reads the four corners behind an ABI pointer into an owned copy.
///
/// # Safety
/// `q` must point to four initialized, aligned points.
unsafe fn corners4(q: *const V) -> [V; 4] {
    // SAFETY: guaranteed by the caller.
    unsafe { q.cast::<[V; 4]>().read() }
}

pub(crate) fn roof_elevation(r: PlanRef<'_>, p: V) -> f64 {
    r.num(c"baseHeight") + (r.num(c"pitch") / 12.) * dot(sub(p, r.point(c"baseA")), r.point(c"up"))
}

/// # Safety
/// The roof plane is null or readable during the calculation.
#[no_mangle]
pub unsafe extern "C" fn roof_z(r: *mut Json, p: V) -> f64 {
    roof_elevation(unsafe { PlanRef::from_raw(r) }, p)
}

unsafe fn under_material(s: *mut Scene, roof: *mut Json, fallback: u32) -> u32 {
    if s.is_null() || roof.is_null() {
        return fallback;
    }
    let owner: *mut Json = if !get(roof, c"dormerId".as_ptr().cast_mut()).is_null() {
        find_id(
            get((*s).plan, c"dormers".as_ptr().cast_mut()),
            text(roof, c"dormerId".as_ptr().cast_mut()),
        )
    } else {
        roof
    };
    return finish(
        s,
        owner,
        c"soffit".as_ptr().cast_mut(),
        plan_color(
            (*s).lib,
            (*s).plan,
            text(
                settings((*s).plan),
                c"roofSoffitMaterial".as_ptr().cast_mut(),
            ),
            15856105u32,
        ),
    );
}

/* Ear clipping also handles L-shaped room floors and manual roof outlines. */

/// Ear-clips a simple polygon and returns vertex index triples in emit
/// order. Clockwise rings are walked in reverse. Near-flat ears are
/// dropped without a triangle, and clipping stops when no ear is left.
fn ear_triangles(q: &[V]) -> Vec<[usize; 3]> {
    let n = q.len();
    let mut area: f64 = 0.0;
    for i in 0..n {
        area += cross(q[i], q[(i + 1) % n]);
    }
    let mut idx: Vec<usize> = if area >= 0.0 {
        (0..n).collect()
    } else {
        (0..n).rev().collect()
    };
    let mut out = Vec::with_capacity(n.saturating_sub(2));
    while idx.len() >= 3 {
        let m = idx.len();
        let mut clipped = None;
        for i in 0..m {
            let (x, y, z) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (u, v0, w) = (q[x], q[y], q[z]);
            let turn = cross(sub(v0, u), sub(w, u));
            if turn < -1e-07 {
                continue;
            }
            if turn > 1e-07 {
                let blocked = idx.iter().any(|&t| {
                    let p = q[t];
                    t != x
                        && t != y
                        && t != z
                        && cross(sub(v0, u), sub(p, u)) > 0.0
                        && cross(sub(w, v0), sub(p, v0)) > 0.0
                        && cross(sub(u, w), sub(p, w)) > 0.0
                });
                if blocked {
                    continue;
                }
                out.push([x, y, z]);
            }
            clipped = Some(i);
            break;
        }
        match clipped {
            Some(i) => {
                idx.remove(i);
            }
            None => break,
        }
    }
    out
}

/// Emits a slab with side walls, a top and an underside.
///
/// # Safety
/// Same contract as [`tri`]; `roof` must be null or a live roof plane.
unsafe fn slab(s: *mut Scene, q: &[V], top: f64, depth: f64, roof: *mut Json, rgb: u32) {
    if !(3..=8192).contains(&q.len()) {
        return;
    }
    // SAFETY: the scene, roof and sink belong to this drawing pass.
    if unsafe { (*s).section_solid } {
        unsafe {
            (*s).cut_index = (*s).cut_index.saturating_add(1);
        }
    }
    let under = unsafe { under_material(s, roof, rgb) };
    slab_faces(
        q,
        depth,
        |p| {
            if roof.is_null() {
                top
            } else {
                unsafe { roof_z(roof, p) }
            }
        },
        rgb,
        under,
        |[a, b, c], color| unsafe { tri(s, a, b, c, color) },
    );
}

fn slab_faces(
    q: &[V],
    depth: f64,
    mut height: impl FnMut(V) -> f64,
    rgb: u32,
    under: u32,
    mut emit: impl FnMut([V3; 3], u32),
) {
    let a: Vec<_> = q.iter().map(|&p| xyz(p, height(p))).collect();
    let lowered = |p: V3| V3 {
        y: p.y - depth,
        ..p
    };
    for i in 0..a.len() {
        let j = (i + 1) % a.len();
        for face in quad_triangles(a[i], lowered(a[i]), lowered(a[j]), a[j]) {
            emit(face, rgb);
        }
    }
    for [x, y, z] in ear_triangles(q) {
        emit([a[x], a[y], a[z]], rgb);
        emit([lowered(a[z]), lowered(a[y]), lowered(a[x])], under);
    }
}

/* Each model is a local signed 16-bit XYZ vertex array, followed by
unsigned 16-bit triples of vertex indices and a material slot per face. */

unsafe fn model(s: *mut Scene, o: *mut Json, w: *mut Json, base: f64) {
    if w.is_null() && !cabinet_type(o).is_null() {
        // SAFETY: the active model pass keeps the scene, library and
        // material owner (or its proxy) live through emission.
        let mut out = unsafe { SceneOutput::bind(s, o) };
        let cab = CabinetUnit::read(unsafe { SurfaceLookup::active((*s).plan) }, out.owner());
        draw_casework(&mut out, cab, base);
        return;
    }
    if w.is_null() && (item_mesh(s, o, base) as i32) != 0 {
        return;
    }
    catalog_mesh(s, o, w, base);
}

#[no_mangle]
pub unsafe extern "C" fn object_model(s: *mut Scene, o: *mut Json, base: f64) {
    model(s, o, null_mut::<Json>(), base);
}

/// Each catalog vertex stores three signed 16-bit coordinates. Each
/// face stores three unsigned vertex indices and an unsigned slot index.
#[derive(Debug, PartialEq, Eq)]
struct MeshSpan {
    offset: usize,
    position_words: usize,
    words: usize,
    bytes: usize,
    stock: bool,
}

impl MeshSpan {
    fn read(mesh: PlanRef<'_>) -> Option<Self> {
        let stock = mesh.has(c"stockOffset");
        let offset = mesh.num(if stock { c"stockOffset" } else { c"offset" });
        if !offset.is_finite() || offset < 0. || offset.fract() != 0. || offset > isize::MAX as f64
        {
            return None;
        }
        let offset = offset as usize;
        if offset % 2 != 0 {
            return None;
        }
        let count = |key: &std::ffi::CStr| {
            let n = mesh.num(key);
            (n >= 1. && n <= f64::from(i32::MAX) && n.fract() == 0.).then_some(n as usize)
        };
        let position_words = count(c"count")?.checked_mul(3)?;
        let words = position_words.checked_add(count(c"triangles")?.checked_mul(4)?)?;
        let bytes = words.checked_mul(2)?;
        let end = offset.checked_add(bytes)?;
        (end <= isize::MAX as usize).then_some(Self {
            offset,
            position_words,
            words,
            bytes,
            stock,
        })
    }

    fn split<'a>(&self, words: &'a [i16]) -> Option<(&'a [i16], &'a [i16])> {
        let data = words.get(..self.words)?;
        data.split_at_checked(self.position_words)
    }

    /// # Safety
    /// The base model buffer has the advertised length and stays
    /// immutable until the last borrow of this catalog pass ends.
    unsafe fn load<'a>(&self, library: &'a Library) -> Option<MeshWords<'a>> {
        if self.stock {
            // stock_bytes describes the decoded address space. Never
            // form a slice of that length over the compressed resource.
            if library.stock.is_null() || self.offset.checked_add(self.bytes)? > library.stock_bytes
            {
                return None;
            }
            return crate::files::cached_stock_mesh(self.offset, self.bytes).map(MeshWords::Stock);
        }
        if library.models.is_null() || self.offset.checked_add(self.bytes)? > library.bytes {
            return None;
        }
        // SAFETY: this range is within the catalog buffer, positive,
        // and fits isize. Only an aligned sequence may be read as i16.
        let start = unsafe { library.models.add(self.offset) }.cast::<i16>();
        if !start.is_aligned() {
            return None;
        }
        Some(MeshWords::Base(unsafe {
            std::slice::from_raw_parts(start, self.words)
        }))
    }
}

enum MeshWords<'a> {
    Base(&'a [i16]),
    Stock(std::rc::Rc<[i16]>),
}

impl MeshWords<'_> {
    fn as_slice(&self) -> &[i16] {
        match self {
            Self::Base(data) => data,
            Self::Stock(data) => data.as_ref(),
        }
    }
}

#[test]
fn mesh_span_checks_offsets_counts_alignment_and_partial_faces() {
    let mut mesh = json::Owned::from_bytes(br#"{"offset":2,"count":3,"triangles":1}"#).unwrap();
    let span = MeshSpan::read(mesh.view()).unwrap();
    let mut words = [0i16; 14];
    words[1] = -34;
    words[10] = -1;
    assert!(span.split(&words[..12]).is_none());
    let mut library = Library {
        models: words.as_mut_ptr().cast(),
        bytes: std::mem::size_of_val(&words),
        ..Default::default()
    };
    // SAFETY: this test owns all 14 words. The shortened descriptors
    // stay inside that allocation and are rejected before any read.
    unsafe {
        let data = span.load(&library).unwrap();
        let (xyz, indices) = span.split(data.as_slice()).unwrap();
        assert_eq!(
            (xyz.len(), indices.len(), xyz[0], indices[0] as u16),
            (9, 4, -34, 65535)
        );
        library.bytes -= 1;
        assert!(span.load(&library).is_none());
        library.models = library.models.add(1);
        mesh.edit().set_number(c"offset", 0.);
        assert!(MeshSpan::read(mesh.view())
            .unwrap()
            .load(&library)
            .is_none());
    }
    for (name, value) in [
        (c"offset", -2.),
        (c"offset", 3.),
        (c"offset", 0.5),
        (c"offset", 1e30),
        (c"count", 0.),
        (c"count", 1.5),
        (c"triangles", -1.),
        (c"triangles", 1e30),
    ] {
        let mut draft = mesh.view().duplicate().unwrap();
        draft.edit().set_number(name, value);
        assert!(MeshSpan::read(draft.view()).is_none());
    }
}

struct CatalogObject<'a> {
    lookup: SurfaceLookup<'a>,
    definition: PlanRef<'a>,
    variant: PlanRef<'a>,
    item: PlanRef<'a>,
    wall: PlanRef<'a>,
}

impl CatalogObject<'_> {
    fn terrain_base<'a>(
        &self,
        level: PlanRef<'_>,
        ground: impl FnOnce() -> Option<TerrainView<'a>>,
        base: f64,
    ) -> f64 {
        let plan = self.lookup.plan;
        if self.wall.is_null()
            && self.definition.is(c"layer", c"plants")
            && level.same_node(first_site_floor(plan))
            && self.item.field(c"props").option(c"followTerrain", true)
        {
            let grade = plan.settings().number(c"grade", site_grade(plan));
            return ground().map_or(grade - 0.6, |g| g.landscape(self.item.xy()))
                + self.item.num(c"elevation");
        }
        base
    }

    fn finishes(&self, out: &mut SceneOutput<'_>, slots: PlanRef<'_>) -> Vec<Option<(u32, bool)>> {
        let free = self.wall.is_null();
        let def = self.definition;
        let dark = free
            && def.has(c"lights")
            && !LightState::read(current_light_set(self.lookup.plan), self.item).on;
        let has_host = !self.item.field(c"host").id().is_empty();
        let fx = def.has(c"fx");
        let props = self.item.field(c"props");
        slots
            .children()
            .map(|entry| {
                let raw = entry.as_text();
                let name = raw.to_bytes();
                let slot = match name {
                    b"flame-glow" => c"flame",
                    b"flameCore-glow" => c"flameCore",
                    b"bulb" if dark => c"bulbOff",
                    b"lens" if dark => c"lensOff",
                    _ => raw,
                };
                let mut material = if free {
                    def.field(c"slots").text(slot)
                } else {
                    slot
                };
                if dark && matches!(material.to_bytes(), b"" | b"light-bulb" | b"light-diffuser") {
                    material = c"glass-frosted";
                }
                // Keep the lookup order, including hidden parts, because it
                // determines material indices in exported models.
                let rgb = out.surface(slot, material, 13153436);
                let replacement = self.lookup.override_for(out.owner(), slot);
                let actual = if replacement.is_empty() {
                    material
                } else {
                    replacement
                };
                let hidden = rgb == u32::MAX
                    || (has_host && name == b"fixtures-countertop-mask")
                    || (fx
                        && ((!props.option(c"fire", true)
                            && (name.starts_with(b"flame") || name.starts_with(b"embers")))
                            || (!props.option(c"pad", true) && name == b"pad")
                            || (!props.option(c"mantel", true) && name == b"mantel")));
                (!hidden).then_some((rgb, actual == c"glass-clear"))
            })
            .collect()
    }

    fn emit(&self, out: &mut SceneOutput<'_>, base: f64, positions: &[i16], faces: &[i16]) {
        let SymbolTransform {
            center,
            rotation,
            sx,
            mut sy,
        } = SymbolTransform::read(self.wall, self.item, self.variant);
        let sizes = if self.wall.is_null() {
            self.variant
        } else {
            self.definition.field(c"defaults")
        };
        let sz = self.item.num(c"height") / sizes.num(c"height").max(0.01);
        if !self.wall.is_null() {
            let sign = if sy < 0. { -1. } else { 1. };
            sy = sign * self.wall.num(c"thickness") / 6.;
        }
        let mesh = self.variant.field(c"mesh");
        let vertices = catalog_vertices(
            positions,
            center,
            rotation,
            base,
            mesh.num(c"scale"),
            [sx, sy, sz],
        );
        let finishes = self.finishes(out, mesh.field(c"slots"));
        let reverse = sx * sy * sz < 0.;
        for face in faces.chunks_exact(4) {
            let Some((points, slot)) = catalog_face(face, &vertices, reverse) else {
                continue;
            };
            if let Some(&Some((rgb, glass))) = finishes.get(slot) {
                out.face(points, rgb, glass);
            }
        }
    }
}

/// # Safety
/// Use a live scene and matching callback context. Its catalog buffers,
/// drawing and terrain must remain readable across nested output. The
/// material owner (the proxy when present) outlives the material book.
#[no_mangle]
pub unsafe extern "C" fn catalog_mesh(s: *mut Scene, o: *mut Json, w: *mut Json, base: f64) {
    let Some(ptr) = std::ptr::NonNull::new(s) else {
        return;
    };
    // SAFETY: copy the pass inputs before any external callback. The
    // scene itself must never be borrowed during a triangle emission.
    let (library, plan, level, ground, owner) = unsafe {
        let scene = ptr.as_ref();
        (
            scene.lib,
            scene.plan,
            scene.level,
            scene.ground,
            if scene.proxy.is_null() {
                o
            } else {
                scene.proxy
            },
        )
    };
    let (lookup, item, wall, level) = unsafe {
        (
            SurfaceLookup::read(library, plan),
            PlanRef::from_raw(o),
            PlanRef::from_raw(w),
            PlanRef::from_raw(level),
        )
    };
    let definition = catalog_definition(lookup.library, item);
    let variant = catalog_variant(definition, item);
    let object = CatalogObject {
        lookup,
        item,
        wall,
        definition,
        variant,
    };
    // SAFETY: only a terrain-following plant reads the terrain of this
    // pass. The view ends before the first output callback can run.
    let base = object.terrain_base(
        level,
        || unsafe { ground.as_ref().and_then(|g| TerrainView::read(g)) },
        base,
    );
    if wall.is_null() && definition.has(c"plant") {
        // SAFETY: the plant generator receives the live catalog entry
        // and the actual placement, even when there is a material proxy.
        unsafe { plant_model(s, o, definition.as_ptr().cast_mut(), base) };
        return;
    }
    // SAFETY: the caller keeps the material owner and callback context
    // alive, including any parent item used in place of this component.
    let mut out = unsafe { SceneOutput::bind(s, owner) };
    let Some(span) = MeshSpan::read(variant.field(c"mesh")) else {
        if wall.is_null() && definition.is_null() {
            let points = footprint_points(
                item.xy(),
                item.num(c"rotation"),
                item.num(c"width"),
                item.num(c"depth"),
            );
            out.block(points, base, base + item.num(c"height"), 12168337);
        }
        return;
    };
    // SAFETY: the scene owns the base buffer through this pass. The
    // decoded stock frame holds a strong reference during nested draws.
    let Some(data) = (unsafe { span.load(&library) }) else {
        return;
    };
    let Some((positions, faces)) = span.split(data.as_slice()) else {
        return;
    };
    object.emit(&mut out, base, positions, faces);
}

fn catalog_vertices(
    positions: &[i16],
    center: V,
    rotation: f64,
    base: f64,
    scale: f64,
    [sx, sy, sz]: [f64; 3],
) -> Vec<V3> {
    let u = rotate(v(1.0, 0.0), rotation);
    let d = perp(u);
    positions
        .chunks_exact(3)
        .map(|p| {
            let q = add(
                center,
                add(
                    mul(u, f64::from(p[0]) * scale * sx),
                    mul(d, f64::from(p[2]) * scale * sy),
                ),
            );
            xyz(q, base + f64::from(p[1]) * scale * sz)
        })
        .collect()
}

fn catalog_face(face: &[i16], vertices: &[V3], reverse: bool) -> Option<([V3; 3], usize)> {
    // Indices and material IDs are unsigned even though positions are signed.
    let &[a, b, c, slot] = face else { return None };
    let vertex = |i: i16| vertices.get(usize::from(i as u16)).copied();
    let (b, c) = if reverse { (c, b) } else { (b, c) };
    Some((
        [vertex(a)?, vertex(b)?, vertex(c)?],
        usize::from(slot as u16),
    ))
}

/// Sorts `(key, item)` pairs by key. `total_cmp` keeps the order total even
/// for NaN keys, so the sort can never panic; equal keys keep input order.
fn sort_by_key_f64<T: Copy>(items: &mut [(f64, T)]) {
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
}

/// Emits a wall piece whose top slopes from `high0` at corners 0 and 3 to
/// `high1` at corners 1 and 2.
///
/// # Safety
/// Same contract as [`tri`].
unsafe fn wall_wedge(
    s: *mut Scene,
    q: [V; 4],
    low: f64,
    mut high0: f64,
    mut high1: f64,
    left: u32,
    right: u32,
) {
    high0 = fmax(high0, low);
    high1 = fmax(high1, low);
    if fabs(high0 - high1) < 1e-06f64 {
        block(s, q, low, high0, left, right);
        return;
    }
    prism(s, q, low, [high0, high1, high1, high0], left, right);
}

/// Collects the visible area of one wall region instead of drawing it.
#[derive(Default)]
struct WallQuery {
    pub region: *mut Json,
    pub area: f64,
}
/// Splits a finish span where the sloping wall top crosses `lo` and `hi`.
/// Returns sorted positions and how many of them are used.
fn finish_cuts(
    span: Range1,
    a: f64,
    height0: f64,
    slope: f64,
    lo: f64,
    hi: f64,
) -> ([f64; 4], usize) {
    let mut cuts = [span.lo, span.hi, 0.0, 0.0];
    let mut n = 2;
    if fabs(slope) > 1e-09 {
        for x in [a + (lo - height0) / slope, a + (hi - height0) / slope] {
            if x > span.lo && x < span.hi {
                cuts[n] = x;
                n += 1;
            }
        }
        for k in 2..n {
            let mut t = k;
            while t > 0 && cuts[t] < cuts[t - 1] {
                cuts.swap(t - 1, t);
                t -= 1;
            }
        }
    }
    (cuts, n)
}

/// Faces of one raised finish panel in emit order: the front, the left and
/// right returns, the bottom and the top.
fn finish_panel(
    u: V,
    w: V,
    front: V,
    back: V,
    z: f64,
    [top0, top1]: [f64; 2],
    right: bool,
) -> [[V3; 4]; 5] {
    let fl = xyz(add(u, front), z);
    let fr = xyz(add(w, front), z);
    let tl = xyz(add(u, front), top0);
    let tr = xyz(add(w, front), top1);
    let bl = xyz(add(u, back), z);
    let br = xyz(add(w, back), z);
    let hl = xyz(add(u, back), top0);
    let hr = xyz(add(w, back), top1);
    [
        if right {
            [fr, fl, tl, tr]
        } else {
            [fl, fr, tr, tl]
        },
        [fl, tl, hl, bl],
        [fr, br, hr, tr],
        [fl, bl, br, fr],
        [tl, tr, hr, hl],
    ]
}

unsafe fn wall_piece(
    s: *mut Scene,
    neighbors: WallSet<'_>,
    mut query: Option<&mut WallQuery>,
    w: *mut Json,
    q: [V; 4],
    base: f64,
    a: f64,
    b: f64,
    low: f64,
    high: f64,
    left: u32,
    right: u32,
    height0: f64,
    height1: f64,
) {
    if b <= a || high <= low {
        return;
    }
    let width: f64 = num(w, c"thickness".as_ptr().cast_mut());
    let mut nl: f64 = width * 0.5f64;
    let mut nr: f64 = (-width) * 0.5f64;
    let normal: V = perp(unit(vec(w)));
    if query.is_none() {
        let sill0 = sill_depth_for(PlanRef::from_raw((*s).plan), PlanRef::from_raw(w));
        let h0: f64 = base + fmin(high, height0 - sill0);
        let h1: f64 = base + fmin(high, height1 - sill0);
        let bottom: f64 = base + low;
        let mut upper: f64 = bottom;
        let pony: *mut Json = get(w, c"pony".as_ptr().cast_mut());
        if !pony.is_null() && num(pony, c"height".as_ptr().cast_mut()) > low {
            let top: f64 = base + num(pony, c"height".as_ptr().cast_mut());
            let lower = wall_range(
                PlanRef::from_raw((*s).plan),
                PlanRef::from_raw(w),
                WALL_LOWER,
            );
            let reverse: bool = flag(w, c"reverseLayers".as_ptr().cast_mut());
            nl = lower.hi;
            nr = lower.lo;
            let p = section_shape(
                PlanRef::from_raw((*s).plan),
                neighbors,
                PlanRef::from_raw(w),
                WALL_LOWER,
                a,
                b,
            );
            let lower_left: u32 = finish(
                s,
                w,
                c"lower-left".as_ptr().cast_mut(),
                (if (reverse as i32) != 0 {
                    15131095
                } else {
                    11964541
                }) as u32,
            );
            let lower_right: u32 = finish(
                s,
                w,
                c"lower-right".as_ptr().cast_mut(),
                (if (reverse as i32) != 0 {
                    11964541
                } else {
                    15131095
                }) as u32,
            );
            wall_wedge(
                s,
                p,
                bottom,
                fmin(h0, top),
                fmin(h1, top),
                lower_left,
                lower_right,
            );
            if (flag(pony, c"cap".as_ptr().cast_mut()) as i32) != 0 && fmin(h0, h1) > top {
                let p = section_shape(
                    PlanRef::from_raw((*s).plan),
                    neighbors,
                    PlanRef::from_raw(w),
                    WALL_CAP,
                    a,
                    b,
                );
                let cap0: u32 = finish(s, w, c"cap".as_ptr().cast_mut(), 13551023u32);
                block(s, p, top, fmin(top + 1.5f64, fmin(h0, h1)), cap0, cap0);
            }
            upper = top;
        }
        let saved = (*s).triangle;
        if (is(
            w,
            c"typeId".as_ptr().cast_mut(),
            c"glass-wall".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !(*s).glass.is_null()
        {
            (*s).triangle = (*s).glass;
        }
        wall_wedge(s, q, upper, h0, h1, left, right);
        (*s).triangle = saved;
    }
    let regions: *mut Json = get((*s).plan, c"wallRegions".as_ptr().cast_mut());
    let region_count: i32 = if query.is_some() { 1 } else { count(regions) };
    {
        let mut i: i32 = 0;
        'cycle1: while i < region_count {
            {
                let r: *mut Json = if let Some(query) = query.as_deref() {
                    query.region
                } else {
                    at(regions, i)
                };
                if query.is_none()
                    && (!is(r, c"wallId".as_ptr().cast_mut(), id(w))
                        || !object_visible((*s).plan, r, c"wall-regions".as_ptr().cast_mut(), true))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let full: bool = flag(r, c"full".as_ptr().cast_mut());
                let right0: bool = is(r, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut());
                let lo: f64 = fmax(
                    low,
                    if (full as i32) != 0 {
                        0.0f64
                    } else {
                        fmin(
                            num(r, c"y0".as_ptr().cast_mut()),
                            num(r, c"y1".as_ptr().cast_mut()),
                        )
                    },
                );
                let hi: f64 = fmin(
                    high,
                    if (full as i32) != 0 {
                        high
                    } else {
                        fmax(
                            num(r, c"y0".as_ptr().cast_mut()),
                            num(r, c"y1".as_ptr().cast_mut()),
                        )
                    },
                );
                if hi <= lo {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let spans = region_ranges(
                    PlanRef::from_raw((*s).plan).field(c"walls"),
                    PlanRef::from_raw(w),
                    PlanRef::from_raw(r),
                    &q,
                );
                if spans.is_empty() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mat: u32 = if query.is_some() {
                    0u32
                } else {
                    surface_finish(
                        s,
                        r,
                        c"face".as_ptr().cast_mut(),
                        c"stone-ledgestone".as_ptr().cast_mut(),
                        11377024u32,
                    )
                };
                let face_offset: f64 = if (right0 as i32) != 0 {
                    fmin(nr, (-width) * 0.5f64)
                } else {
                    fmax(nl, width * 0.5f64)
                };
                let back: V = mul(normal, face_offset);
                let front: V = add(
                    back,
                    mul(
                        normal,
                        if (right0 as i32) != 0 {
                            (-0.25f64)
                        } else {
                            0.25f64
                        },
                    ),
                );
                let slope: f64 = (height1 - height0) / (b - a);
                for &span in &spans {
                    let (cuts, used) = finish_cuts(span, a, height0, slope, lo, hi);
                    for pair in cuts[..used].windows(2) {
                        let (x, y) = (pair[0], pair[1]);
                        let z: f64 = base + lo;
                        let tops = [x, y]
                            .map(|t| base + clamp(height0 + slope * (clamp(t, a, b) - a), lo, hi));
                        if fmax(tops[0], tops[1]) <= z + 0.001f64 || y - x < 0.001f64 {
                            continue;
                        }
                        if let Some(query) = query.as_deref_mut() {
                            query.area += (y - x) * ((tops[0] - z) + (tops[1] - z)) * 0.5f64;
                            continue;
                        }
                        let panel =
                            finish_panel(along(w, x), along(w, y), front, back, z, tops, right0);
                        for [p0, p1, p2, p3] in panel {
                            quad(s, p0, p1, p2, p3, mat);
                        }
                    }
                }
            }
            i += 1;
        }
    }
}

/// Most rises one level may collect.
const RISE_LIMIT: usize = 65536;

/// # Safety
/// `wall` must be a live wall.
unsafe fn add_profile(
    all: &mut Vec<Rise>,
    wall: *mut Json,
    a: f64,
    b: f64,
    za: f64,
    zb: f64,
    rule: i32,
) {
    if b < a {
        add_profile(all, wall, b, a, zb, za, rule);
        return;
    }
    if b - a < 1e-06f64
        || (rule == 0 && za <= wall_top(wall, a) + 0.0001f64 && zb <= wall_top(wall, b) + 0.0001f64)
        || all.len() >= RISE_LIMIT
    {
        return;
    }
    all.push(Rise {
        wall,
        a,
        b,
        start: za,
        end: zb,
        rule,
    });
}

unsafe fn wall_rise(all: &mut Vec<Rise>, wall: *mut Json, a: f64, b: f64, za: f64, zb: f64) {
    add_profile(all, wall, a, b, za, zb, 0);
}

unsafe fn roof_profiles(p: *mut Json, index: i32, f: *mut Faces, rises: &mut Vec<Rise>) {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let level: *mut Json = at(levels, index);
    if count(planes) == 0 {
        return;
    }
    let mut own: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                if (is(r, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                    && get(r, c"dormerId".as_ptr().cast_mut()).is_null()
                    && get(r, c"returnOf".as_ptr().cast_mut()).is_null()
                {
                    own = true;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    let rooflevel: *mut Json = if (own as i32) != 0 {
        level
    } else {
        at(levels, index - 1)
    };
    if rooflevel.is_null() {
        return;
    }
    let edges = face_edges(f);
    {
        let mut i: usize = 0;
        'cycle2: while i < edges.len() {
            {
                let e: Stretch = edges[i];
                let w: *mut Json = e.wall;
                let opt: *mut Json = get(w, c"roof".as_ptr().cast_mut());
                let exterior: bool = (((e.left < 0) as i32) != ((e.right < 0) as i32));
                let knee: bool = flag(opt, c"knee".as_ptr().cast_mut());
                if (w.is_null()
                    || !get(w, c"heightB".as_ptr().cast_mut()).is_null()
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"foundation".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"deck-railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (!knee
                        && (!own
                            || !exterior
                            || num(w, c"height".as_ptr().cast_mut())
                                < num(level, c"height".as_ptr().cast_mut()) - 1.0f64)))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let u: V = unit(vec(w));
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let normal: V = mul(perp(u), num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64);
                let xa: f64 = dot(sub(e.a, a), u);
                let xb: f64 = dot(sub(e.b, a), u);
                let lo: f64 = fmin(xa, xb);
                let hi: f64 = fmax(xa, xb);
                let start: usize = rises.len();
                let mut cut: bool = (knee as i32) != 0
                    || (flag(opt, c"extendDown".as_ptr().cast_mut()) as i32) != 0;
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(planes) {
                        {
                            let r: *mut Json = at(planes, j);
                            if !is(r, c"levelId".as_ptr().cast_mut(), id(rooflevel))
                                || !get(r, c"returnOf".as_ptr().cast_mut()).is_null()
                                || !get(r, c"dormerId".as_ptr().cast_mut()).is_null()
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let clip: *mut Json = get(r, c"clipWalls".as_ptr().cast_mut());
                            {
                                let mut k: i32 = 0;
                                while k < count(clip) {
                                    if strcmp(str(at(clip, k)), id(w)) == 0 {
                                        cut = true;
                                    }
                                    k += 1;
                                }
                            }
                            {
                                let mut side: i32 = -1i32;
                                while side <= 1 {
                                    {
                                        let origin: V = add(a, mul(normal, side as f64));
                                        let ring = get(r, c"outline".as_ptr().cast_mut());
                                        for span in ring_intervals(
                                            PlanRef::from_raw(ring),
                                            origin,
                                            u,
                                            lo,
                                            hi,
                                            256,
                                        ) {
                                            let (x, y) = (span.lo, span.hi);
                                            let base: f64 =
                                                num(level, c"elevation".as_ptr().cast_mut())
                                                    + num(r, c"thickness".as_ptr().cast_mut());
                                            let z0: f64 = roof_z(r, add(origin, mul(u, x))) - base;
                                            let z1: f64 = roof_z(r, add(origin, mul(u, y))) - base;
                                            add_profile(rises, w, x, y, z0, z1, 1);
                                        }
                                    }
                                    side += 2;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                if cut {
                    for rise in &mut rises[start..] {
                        rise.rule = 2;
                    }
                }
            }
            i += 1;
        }
    }
}

fn rise_at(r: Rise, x: f64) -> f64 {
    return r.start + ((r.end - r.start) * (x - r.a)) / (r.b - r.a);
}

/// Orders rises by wall address, then by start distance, so every wall's
/// rises form one sorted run that [`wall_profile`] can binary search.
/// `total_cmp` keeps the order total even for NaN distances.
fn rise_order(r: &Rise, s: &Rise) -> std::cmp::Ordering {
    (r.wall as usize)
        .cmp(&(s.wall as usize))
        .then(r.a.total_cmp(&s.a))
}

/// Views a profile list as a slice.
///
/// # Safety
/// When `p.n > 0`, `p.items` must point to `p.n` initialized rises that
/// nothing writes for the lifetime `'a`.
unsafe fn rise_slice<'a>(p: Profiles) -> &'a [Rise] {
    // SAFETY: guaranteed by the caller.
    unsafe { view(p.items, p.n) }
}

/// Where the rises of wall `w` sit in a list sorted with [`rise_order`].
fn wall_run(rises: &[Rise], w: *mut Json) -> std::ops::Range<usize> {
    let lo = rises.partition_point(|r| (r.wall as usize) < (w as usize));
    let len = rises[lo..].iter().take_while(|r| r.wall == w).count();
    lo..lo + len
}

/// The run of rises that belong to wall `w`, as a borrowed view.
///
/// # Safety
/// `all` must be sorted with [`rise_order`] and meet the [`rise_slice`]
/// contract. The result borrows `all.items` and must not outlive it.
#[no_mangle]
pub unsafe extern "C" fn wall_profile(all: Profiles, w: *mut Json) -> Profiles {
    // SAFETY: guaranteed by the caller.
    let run = wall_run(unsafe { rise_slice(all) }, w);
    Profiles {
        items: if run.is_empty() {
            null_mut::<Rise>()
        } else {
            // SAFETY: the run lies inside the list, so the offset does too.
            unsafe { all.items.add(run.start) }
        },
        n: run.len() as i32,
        capacity: 0,
    }
}

/// Wall height at `x` from its own top and the rises that span `region`.
/// Ceilings raise the wall, roofs limit it, and a cutting roof may also
/// lower it, though never below a foot.
fn profile_top(own: f64, rises: &[Rise], x: f64, region: f64) -> f64 {
    let mut result = own;
    let mut roof = f64::INFINITY;
    let mut cut = false;
    for &r in rises {
        if r.a > region {
            break;
        }
        if r.b < region {
            continue;
        }
        if r.rule != 0 {
            roof = fmin(roof, rise_at(r, x));
            cut |= r.rule == 2;
        } else {
            result = fmax(result, rise_at(r, x));
        }
    }
    if !roof.is_finite() {
        result
    } else if cut {
        fmax(12.0, roof)
    } else {
        fmax(result, roof)
    }
}

pub(crate) fn wall_profile_height(wall: PlanRef<'_>, rises: &[Rise], x: f64, region: f64) -> f64 {
    profile_top(wall_height_at(wall, x), rises, x, region)
}

/// # Safety
/// `w` must be a live wall and `profile` must meet the [`rise_slice`]
/// contract.
#[no_mangle]
pub unsafe extern "C" fn top_at(w: *mut Json, profile: Profiles, x: f64, region: f64) -> f64 {
    // SAFETY: guaranteed by the caller.
    unsafe { wall_profile_height(PlanRef::from_raw(w), rise_slice(profile), x, region) }
}

unsafe fn profiled_wall(
    s: *mut Scene,
    neighbors: WallSet<'_>,
    mut query: Option<&mut WallQuery>,
    w: *mut Json,
    profile: &[Rise],
    ends: [V; 4],
    base: f64,
    a: f64,
    b: f64,
    low: f64,
    high: f64,
    left: u32,
    right: u32,
) {
    if b - a < 1e-06f64 || high <= low {
        return;
    }
    let sections: bool = (shared_side((*s).faces, w, true) as i32) != 0
        || (shared_side((*s).faces, w, false) as i32) != 0;
    if profile.is_empty() && !sections {
        wall_piece(
            s,
            neighbors,
            query,
            w,
            ends,
            base,
            a,
            b,
            low,
            high,
            left,
            right,
            wall_top(w, a),
            wall_top(w, b),
        );
        return;
    }
    let edges = face_edges((*s).faces);
    let capacity: i32 = profile.len() as i32 * 4
        + 2
        + (if (sections as i32) != 0 {
            (edges.len() as i32 * 2)
        } else {
            0
        });
    let mut cuts: Vec<f64> = Vec::with_capacity(usize::try_from(capacity).unwrap_or(0));
    cuts.push(a);
    cuts.push(b);
    if sections {
        let dir: V = unit(vec(w));
        let start: V = pt(w, c"a".as_ptr().cast_mut());
        for e in edges.iter().filter(|e| e.wall == w) {
            for p in [e.a, e.b] {
                let t = dot(sub(p, start), dir);
                if t > a && t < b {
                    cuts.push(t);
                }
            }
        }
    }
    let total = profile.len() as i32;
    for (i, &r) in profile.iter().enumerate() {
        if r.a >= b {
            break;
        }
        if r.b <= a {
            continue;
        }
        if r.a > a {
            cuts.push(r.a);
        }
        if r.b < b {
            cuts.push(r.b);
        }
        let room = capacity - 2 * (total - i as i32);
        for j in (0..=i).rev() {
            if cuts.len() as i32 >= room {
                break;
            }
            let t: Rise = if j == i {
                Rise {
                    wall: w,
                    a: a,
                    b: b,
                    start: wall_top(w, a),
                    end: wall_top(w, b),
                    ..Default::default()
                }
            } else {
                profile[j]
            };
            let x: f64 = fmax(a, fmax(r.a, t.a));
            let y: f64 = fmin(b, fmin(r.b, t.b));
            if y <= x {
                continue;
            }
            let dx: f64 = rise_at(r, x) - rise_at(t, x);
            let dy: f64 = rise_at(r, y) - rise_at(t, y);
            if dx * dy < 0.0f64 {
                cuts.push(x + (dx * (y - x)) / (dx - dy));
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    let side: V = mul(
        perp(unit(vec(w))),
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
    );
    {
        for span in cuts.windows(2) {
            {
                let (x, y) = (span[0], span[1]);
                let mid: f64 = (x + y) * 0.5f64;
                if y - x < 1e-06f64 {
                    continue;
                }
                let h0: f64 = profile_top(wall_top(w, x), profile, x, mid);
                let h1: f64 = profile_top(wall_top(w, y), profile, y, mid);
                let start: V = along(w, x);
                let end: V = along(w, y);
                let part: [V; 4] = [
                    if x == a { ends[0] } else { add(start, side) },
                    if y == b { ends[1] } else { add(end, side) },
                    if y == b { ends[2] } else { sub(end, side) },
                    if x == a { ends[3] } else { sub(start, side) },
                ];
                let mut pair: [u32; 2] = [left, right];
                if (sections as i32) != 0 && query.is_none() {
                    {
                        let mut side0: i32 = 0;
                        while side0 < 2 {
                            {
                                let is_left: bool = side0 == 0;
                                let mut slot: [i8; 128] = [0; 128];
                                let room: i32 = side_room((*s).faces, w, is_left, along(w, mid));
                                face_slot((*s).faces, w, is_left, room, &raw mut slot as *mut i8);
                                let mut section: Scene = *s;
                                section.room = room;
                                pair[side0 as usize] = finish(
                                    &raw mut section,
                                    w,
                                    &raw mut slot as *mut i8,
                                    (if (is(
                                        w,
                                        c"kind".as_ptr().cast_mut(),
                                        c"foundation".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                    {
                                        11184294
                                    } else {
                                        16052454
                                    }) as u32,
                                );
                            }
                            side0 += 1;
                        }
                    }
                }
                wall_piece(
                    s,
                    neighbors,
                    query.as_deref_mut(),
                    w,
                    part,
                    base,
                    x,
                    y,
                    low,
                    high,
                    pair[0],
                    pair[1],
                    h0,
                    h1,
                );
            }
        }
    }
}

mod output {
    use super::*;
    /// A synchronous pass through a native scene. The material book can keep
    /// the current owner after drawing, so owners come from the plan. Temporary
    /// geometry can only supply points and cuts, never a material owner.
    pub(crate) struct SceneOutput<'a> {
        scene: std::ptr::NonNull<Scene>,
        plan: PlanRef<'a>,
        owner: PlanRef<'a>,
        framing: bool,
    }

    impl<'a> SceneOutput<'a> {
        /// # Safety
        /// The scene and its callbacks satisfy scene_build for this pass. The
        /// initial owner is null or readable throughout this pass. When a
        /// book is present the material owner also lives through every use
        /// of that book, including a permanent proxy for temporary geometry.
        pub(crate) unsafe fn bind(scene: *mut Scene, owner: *mut Json) -> Self {
            let ptr = std::ptr::NonNull::new(scene).expect("live scene");
            // SAFETY: the scene and owner belong to the active build. Do not
            // hold a reference to the scene across a call to the triangle sink.
            let (plan, owner, framing) = unsafe {
                (
                    PlanRef::from_raw((*scene).plan),
                    PlanRef::from_raw(owner),
                    (*scene).framing,
                )
            };
            Self {
                scene: ptr,
                plan,
                owner,
                framing,
            }
        }
        /// # Safety
        /// The same guarantees as bind apply to this local scene copy,
        /// including a stable proxy if the owner is temporary. The pass
        /// cannot outlive the stack slot used to hold this copy.
        pub(crate) unsafe fn local(scene: &'a mut Scene, owner: *mut Json) -> Self {
            unsafe { Self::bind(scene, owner) }
        }

        /// Select the room at the opening without changing the room that
        /// the next part of the scene will use.
        pub(crate) fn wall_paint(&mut self, left: bool, position: V) -> u32 {
            // SAFETY: bind pins the scene, the graph with its optional tags
            // and the owner's storage. Only this lookup can update the book.
            let mut scene = unsafe { *self.scene.as_ptr() };
            let wall = self.owner.as_ptr().cast_mut();
            let mut slot = [0i8; 128];
            if !scene.faces.is_null() {
                let faces = unsafe { FaceView::from_raw(scene.faces) };
                scene.room = nearest_room(faces.edges(), wall, left, position);
                unsafe { wall_finish_slot(faces, wall, left, scene.room, &mut slot) };
            }
            let name = if slot[0] != 0 {
                fixed_cstr(&slot)
            } else if left {
                c"left"
            } else {
                c"right"
            };
            // The local copy shares the scene's book. It retains only
            // the bound owner and copies the temporary slot name.
            unsafe {
                surface_finish(
                    &mut scene,
                    wall,
                    name.as_ptr().cast_mut(),
                    null_mut(),
                    16052454,
                )
            }
        }

        pub(crate) fn plan(&self) -> PlanRef<'a> {
            self.plan
        }
        pub(crate) fn owner(&self) -> PlanRef<'a> {
            self.owner
        }
        pub(crate) fn framing(&self) -> bool {
            self.framing
        }

        pub(crate) fn part(
            &mut self,
            collection: &std::ffi::CStr,
            index: Option<i32>,
            layer: &'static std::ffi::CStr,
        ) {
            let parent = self.plan.field(collection);
            self.owner = index.map_or(parent, |i| parent.at(i));
            // SAFETY: the owner is from this drawing, and the layer is static.
            unsafe {
                scene_part(
                    self.scene.as_ptr(),
                    self.owner.as_ptr().cast_mut(),
                    layer.as_ptr().cast_mut(),
                )
            }
        }

        /// The room influences material selection and section output. The
        /// previous value must survive nested draws and early returns.
        pub(crate) fn with_room_at<R>(&mut self, at: V, draw: impl FnOnce(&mut Self) -> R) -> R {
            struct Restore {
                scene: std::ptr::NonNull<Scene>,
                room: i32,
            }
            impl Drop for Restore {
                fn drop(&mut self) {
                    // SAFETY: this private guard stays inside its bound pass.
                    unsafe {
                        (*self.scene.as_ptr()).room = self.room;
                    }
                }
            }
            let ptr = self.scene.as_ptr();
            // SAFETY: bind keeps the graph alive. Never hold a reference
            // into the scene across a call to the triangle sink.
            let (faces, room) = unsafe { ((*ptr).faces, (*ptr).room) };
            let _restore = Restore {
                scene: self.scene,
                room,
            };
            if !faces.is_null() {
                let index = unsafe { FaceView::from_raw(faces) }.room_at(at);
                unsafe {
                    (*ptr).room = index;
                }
            }
            draw(self)
        }

        /// Resolve material owners from the drawing that backs this book.
        /// A temporary layout can supply an identity, never its own storage.
        pub(crate) fn for_item(
            &mut self,
            collection: &std::ffi::CStr,
            item: PlanRef<'_>,
        ) -> SceneOutput<'_> {
            SceneOutput {
                scene: self.scene,
                plan: self.plan,
                framing: self.framing,
                owner: self
                    .plan
                    .field(collection)
                    .resolve_child(item.as_ptr().cast_mut()),
            }
        }

        pub(crate) fn has_book(&self) -> bool {
            // SAFETY: bind keeps the scene header live.
            unsafe { !(*self.scene.as_ptr()).book.is_null() }
        }

        pub(crate) fn floor_base(&self, library: PlanRef<'_>) -> f64 {
            let ptr = self.scene.as_ptr();
            // SAFETY: bind pins this level and the optional room graph.
            let (level, graph, index) =
                unsafe { (PlanRef::from_raw((*ptr).level), (*ptr).faces, (*ptr).room) };
            let base = level.num(c"elevation");
            if graph.is_null() {
                return base;
            }
            let faces = unsafe { FaceView::from_raw(graph) };
            let Some(room) = faces.room(index) else {
                return base;
            };
            let tag = self.plan.field(c"roomTags").resolve_child(room.tag);
            base + room_base_offset(library, self.plan, level, tag)
        }

        pub(crate) fn in_section<R>(
            &mut self,
            solid: bool,
            draw: impl FnOnce(&mut Self) -> R,
        ) -> R {
            struct Restore {
                scene: std::ptr::NonNull<Scene>,
                solid: bool,
            }
            impl Drop for Restore {
                fn drop(&mut self) {
                    // SAFETY: this guard cannot outlive the bound scene.
                    unsafe {
                        (*self.scene.as_ptr()).section_solid = self.solid;
                    }
                }
            }
            let ptr = self.scene.as_ptr();
            // SAFETY: the pass owns writes to the header. No borrow of the
            // header or change of callback is needed while drawing the caps.
            let _restore = Restore {
                scene: self.scene,
                solid: unsafe { (*ptr).section_solid },
            };
            unsafe {
                (*ptr).section_solid = solid;
            }
            draw(self)
        }

        fn count_cut(&mut self, always: bool) {
            let ptr = self.scene.as_ptr();
            // SAFETY: no callback can interrupt this header update.
            unsafe {
                if always || (*ptr).section_solid {
                    (*ptr).cut_index = (*ptr).cut_index.saturating_add(1);
                }
            }
        }

        /// Stream a flat sheet through a local filter. The native sink and its
        /// context stay paired for the entire pass, including nested draws.
        pub(crate) fn sheet_triangles(
            &mut self,
            profile: &SheetProfile<'_>,
            top: f64,
            depth: f64,
            color: u32,
            mut emit: impl FnMut(&mut Self, [V3; 3], u32),
        ) {
            if !(3..=8192).contains(&profile.outline.len()) || depth <= 0. {
                return;
            }
            self.count_cut(true);
            self.in_section(depth > 0.001, |s| {
                let area = profile.sweep(None, &mut |strip| {
                    if let Strip::Fill {
                        left,
                        right,
                        y0,
                        y1,
                    } = strip
                    {
                        strip_faces(
                            strip_corners(left, right, y0, y1),
                            [right.x0 - left.x0, right.x1 - left.x1],
                            depth,
                            |_| top,
                            color,
                            color,
                            |tri, rgb| emit(s, tri, rgb),
                        );
                    }
                });
                if area < 0. {
                    s.count_cut(false);
                    slab_faces(
                        profile.outline,
                        depth,
                        |_| top,
                        color,
                        color,
                        |tri, rgb| emit(s, tri, rgb),
                    );
                }
            });
        }

        pub(crate) fn block_triangles(
            &mut self,
            corners: [V; 4],
            lo: f64,
            hi: f64,
            rgb: u32,
            mut emit: impl FnMut(&mut Self, [V3; 3], u32),
        ) {
            if hi <= lo {
                return;
            }
            self.count_cut(false);
            for face in prism_faces(corners, lo, [hi; 4]) {
                let [a, b, c, d] = face.corners;
                for tri in quad_triangles(a, b, c, d) {
                    emit(self, tri, rgb);
                }
            }
        }

        pub(crate) fn solid(
            &mut self,
            ring: &[V],
            lo: f64,
            hi: f64,
            color: u32,
            cuts: PlanRef<'_>,
        ) {
            if !(3..=8192).contains(&ring.len()) || hi <= lo {
                return;
            }
            self.sheet(
                &SheetProfile::new(ring).openings(cuts.children()),
                hi,
                hi - lo,
                color,
            );
        }

        pub(crate) fn material(&mut self, slot: &'static std::ffi::CStr, fallback: u32) -> u32 {
            // SAFETY: only the saved drawing supplies the retained owner.
            unsafe {
                finish(
                    self.scene.as_ptr(),
                    self.owner.as_ptr().cast_mut(),
                    slot.as_ptr().cast_mut(),
                    fallback,
                )
            }
        }

        pub(crate) fn surface(
            &mut self,
            slot: &std::ffi::CStr,
            base: &std::ffi::CStr,
            fallback: u32,
        ) -> u32 {
            // SAFETY: the book retains only the drawing owner and its own
            // material entries. The slot is copied, and the base name is read here.
            unsafe {
                surface_finish(
                    self.scene.as_ptr(),
                    self.owner.as_ptr().cast_mut(),
                    slot.as_ptr().cast_mut(),
                    base.as_ptr().cast_mut(),
                    fallback,
                )
            }
        }

        /// Mark just the material lookup. The triangle callback must see
        /// the caller's original molding index.
        pub(crate) fn molding_surface(
            &mut self,
            index: i32,
            slot: &std::ffi::CStr,
            base: &std::ffi::CStr,
            fallback: u32,
        ) -> u32 {
            // SAFETY: bind grants exclusive access for this pass. The lookup
            // copies its slot and invokes no external scene callbacks.
            let saved = unsafe {
                let scene = self.scene.as_mut();
                std::mem::replace(&mut scene.molding, index.saturating_add(1))
            };
            let color = self.surface(slot, base, fallback);
            unsafe {
                self.scene.as_mut().molding = saved;
            }
            color
        }

        pub(crate) fn triangle(&mut self, a: V3, b: V3, c: V3, color: u32) {
            self.face([a, b, c], color, false);
        }

        pub(crate) fn face(&mut self, [a, b, c]: [V3; 3], color: u32, glass: bool) {
            // SAFETY: bind ties this pass to a live callback and context.
            // Resolve them afresh for each face and release the scene
            // borrow before the callback can reenter another pass.
            let (sink, user) = unsafe {
                let scene = self.scene.as_ref();
                let sink = if glass && !scene.glass.is_null() {
                    scene.glass
                } else {
                    scene.triangle
                };
                (sink, scene.user)
            };
            unsafe { sink.emit(user, a, b, c, color) };
        }

        pub(crate) fn cylinder(
            &mut self,
            [a, b]: [V3; 2],
            [ra, rb]: [f64; 2],
            sides: i32,
            color: u32,
        ) {
            let axis = normalized(plus(b, times(a, -1.)));
            if !(3..=128).contains(&sides) || dot3(axis, axis) < 0.5 || ra.max(rb) < 1e-5 {
                return;
            }
            // SAFETY: the scene belongs to this pass. Release the exclusive
            // borrow before the first triangle callback can reenter it.
            unsafe {
                let scene = self.scene.as_mut();
                if scene.section_solid {
                    scene.cut_index = scene.cut_index.saturating_add(1);
                }
            }
            for [p0, p1, p2] in cylinder_triangles(a, b, axis, ra, rb, sides) {
                self.triangle(p0, p1, p2, color);
            }
        }

        pub(crate) fn bar(&mut self, a: V, b: V, width: f64, low: f64, high: f64, color: u32) {
            if width > 0.0001 && dist(a, b) > 0.0001 {
                self.beam(a, b, width, low, high, color);
            }
        }

        pub(crate) fn beam(&mut self, a: V, b: V, width: f64, low: f64, high: f64, color: u32) {
            self.block(beam_points(a, b, width), low, high, color);
        }
        pub(crate) fn block(&mut self, points: [V; 4], low: f64, high: f64, color: u32) {
            // SAFETY: bind guarantees the sink. All coordinates are copied.
            unsafe { block(self.scene.as_ptr(), points, low, high, color, color) }
        }
        pub(crate) fn panel(&mut self, points: &[V], top: f64, depth: f64, color: u32) {
            // SAFETY: the slice is read synchronously with no roof projection.
            unsafe { slab(self.scene.as_ptr(), points, top, depth, null_mut(), color) }
        }
        pub(crate) fn sheet(
            &mut self,
            profile: &SheetProfile<'_>,
            top: f64,
            depth: f64,
            color: u32,
        ) {
            // SAFETY: the sink receives only copied coordinates and colors.
            unsafe { draw_sheet(self.scene.as_ptr(), profile, top, depth, null_mut(), color) }
        }
        pub(crate) fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, color: u32) {
            // SAFETY: bind guarantees the sink. All coordinates are copied.
            unsafe { quad(self.scene.as_ptr(), a, b, c, d, color) }
        }
    }
}
pub(crate) use output::SceneOutput;

fn vent_model(out: &mut SceneOutput<'_>, c: V, u: V, normal: V, top: f64, height: f64) {
    let p = add(c, mul(normal, 0.1));
    out.beam(
        sub(p, mul(u, 8.)),
        add(p, mul(u, 8.)),
        0.4,
        top - height,
        top,
        2566699,
    );
    let p = add(c, mul(normal, 0.35));
    for i in 0..=4 {
        let y = top - height * f64::from(i) / 4.;
        let half = mul(u, if i == 0 || i == 4 { 8. } else { 7. });
        out.beam(
            sub(p, half),
            add(p, half),
            0.3,
            fmax(top - height, y - 0.35),
            fmin(top, y + 0.35),
            10659497,
        );
    }
}

fn foundation_sills(
    out: &mut SceneOutput<'_>,
    graph: FaceView<'_>,
    ends: [V; 4],
    top: f64,
    depth: f64,
) {
    let wall = out.owner();
    let u = unit(wall.direction());
    let normal = perp(u);
    let len = length(wall.direction());
    let start = wall.point(c"a");
    let th = wall.num(c"thickness");
    let width = fmin(th, clamp(wall.number(c"sillWidth", 5.5), 0.5, 48.));
    let count = clamp(round(wall.number(c"sillCount", 1.)), 1., 4.) as i32;
    let color = out.material(c"sill", 11833185);
    let mut runs = graph
        .edges()
        .iter()
        .copied()
        .filter(|e| e.wall == wall.as_ptr().cast_mut())
        .peekable();
    let whole = runs.peek().is_none().then(|| Stretch {
        a: start,
        b: wall.point(c"b"),
        wall: wall.as_ptr().cast_mut(),
        left: -1,
        right: -1,
    });
    for e in runs.chain(whole) {
        let mut a = [V::default(); 12];
        let mut b = [V::default(); 12];
        a[..4].copy_from_slice(&ends);
        let mut n = 4;
        if dist(e.a, start) > 0.51 {
            n = clip_into(&a[..n], u, dot(e.a, u), &mut b);
            a[..n].copy_from_slice(&b[..n]);
        }
        if dot(sub(e.b, start), u) < len - 0.51 {
            n = clip_into(&a[..n], mul(u, -1.), -dot(e.b, u), &mut b);
            a[..n].copy_from_slice(&b[..n]);
        }
        let mid = dot(start, normal) + f64::from(outside_span(e)) * (th - width) / 2.;
        n = clip_into(&a[..n], normal, mid - width / 2., &mut b);
        n = clip_into(&b[..n], mul(normal, -1.), -mid - width / 2., &mut a);
        if n < 3 {
            continue;
        }
        for k in 0..count {
            let gap = if k == count - 1 {
                0.
            } else {
                fmin(depth / f64::from(count) * 0.15, 0.02)
            };
            out.panel(
                &a[..n],
                top - depth + f64::from(k + 1) * depth / f64::from(count) - gap,
                depth / f64::from(count) - gap,
                color,
            );
        }
    }
}

fn foundation_wall(
    out: &mut SceneOutput<'_>,
    graph: FaceView<'_>,
    ends: [V; 4],
    base: f64,
    height: f64,
) {
    let (plan, wall) = (out.plan(), out.owner());
    let sill = sill_depth_for(plan, wall);
    if has_wall_footing(plan, wall) && layer_visible(plan, c"footings", true) {
        let corners = footing_points(plan, wall, graph);
        let concrete = out.material(c"footing", 11184294);
        let depth = wall.number(
            c"footingDepth",
            plan.field(c"foundation").number(c"footingDepth", 8.),
        );
        out.block(corners, base - depth, base - 0.05, concrete);
    }
    if sill > 0. && layer_visible(plan, c"foundation", true) {
        foundation_sills(out, graph, ends, base + height, sill);
    }
    if !out.framing() {
        if let Some(layout) = VentLayout::new(plan, wall, graph) {
            layout.visit(|c, u, n, t, h| vent_model(out, c, u, n, t, h));
        }
    }
}

unsafe fn wall_model(
    s: *mut Scene,
    neighbors: WallSet<'_>,
    mut query: Option<&mut WallQuery>,
    w: *mut Json,
    base: f64,
    floor_thickness: f64,
    profile: &[Rise],
) {
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"divider".as_ptr().cast_mut(),
    ) {
        return;
    }
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
    ) {
        if !(*s).framing {
            let mut rails: RailList = RailList::default();
            railing_runs((*s).plan, w, &raw mut rails);
            render_rails(s, &mut rails);
        }
        return;
    }
    let height: f64 = num(w, c"height".as_ptr().cast_mut());
    let len: f64 = length(vec(w));
    let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"slab-footing".as_ptr().cast_mut(),
    ) {
        let corners = neighbors.outline(PlanRef::from_raw(w));
        block(
            s,
            corners,
            base - fmax(1.0f64, height),
            base - 0.0625f64,
            finish(s, w, c"left".as_ptr().cast_mut(), 11184294u32),
            finish(s, w, c"right".as_ptr().cast_mut(), 11184294u32),
        );
        return;
    }
    let ops: *mut Json = get((*s).plan, c"openings".as_ptr().cast_mut());
    let insets: *mut Json = masonry_cuts(s, w);
    let mut keyed: Vec<(f64, *mut Json)> =
        Vec::with_capacity(usize::try_from(count(ops) + count(insets)).unwrap_or(0));
    for i in 0..count(ops) {
        let o = at(ops, i);
        if is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
            keyed.push((num(o, c"offset".as_ptr().cast_mut()), o));
        }
    }
    for i in 0..count(insets) {
        let o = at(insets, i);
        keyed.push((num(o, c"offset".as_ptr().cast_mut()), o));
    }
    sort_by_key_f64(&mut keyed);
    let items: Vec<*mut Json> = keyed.into_iter().map(|(_, o)| o).collect();
    let n = items.len() as i32;
    let ends = neighbors.outline(PlanRef::from_raw(w));
    let mut left: u32 = 0u32;
    let mut right: u32 = 0u32;
    if query.is_none() {
        let c: u32 = (if (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            11184294
        } else {
            16052454
        }) as u32;
        left = finish(s, w, c"left".as_ptr().cast_mut(), c);
        right = finish(s, w, c"right".as_ptr().cast_mut(), c);
        let foundation: *mut Json = get((*s).plan, c"foundation".as_ptr().cast_mut());
        if is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ) {
            // SAFETY: w and the current face graph belong to this scene pass.
            let (mut out, graph) =
                unsafe { (SceneOutput::bind(s, w), FaceView::from_raw((*s).faces)) };
            foundation_wall(&mut out, graph, ends, base, height);
        } else if !(*s).framing
            && (visible((*s).plan, c"floors".as_ptr().cast_mut(), true) as i32) != 0
        {
            let on_slab: bool = (flag(foundation, c"built".as_ptr().cast_mut()) as i32) != 0
                && (is(
                    foundation,
                    c"type".as_ptr().cast_mut(),
                    c"slab".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                && (is(w, c"levelId".as_ptr().cast_mut(), id(site_floor((*s).plan))) as i32) != 0;
            if !on_slab {
                block(
                    s,
                    ends,
                    base - floor_thickness,
                    base,
                    11839897u32,
                    11839897u32,
                );
            }
        }
    }
    let normal: V = mul(perp(unit(vec(w))), th / 2.0f64);
    let mut start: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i <= n {
            {
                let o: *mut Json = items.get(i as usize).copied().unwrap_or(null_mut());
                let a: f64 = if i < n {
                    clamp(
                        num(o, c"offset".as_ptr().cast_mut())
                            - num(o, c"width".as_ptr().cast_mut()) / 2.0f64,
                        start,
                        len,
                    )
                } else {
                    len
                };
                let b: f64 = if i < n {
                    clamp(
                        num(o, c"offset".as_ptr().cast_mut())
                            + num(o, c"width".as_ptr().cast_mut()) / 2.0f64,
                        a,
                        len,
                    )
                } else {
                    len
                };
                let x: V = along(w, start);
                let y: V = along(w, a);
                let z: V = along(w, b);
                if a > start {
                    let mut q: [V; 4] = [
                        add(x, normal),
                        add(y, normal),
                        sub(y, normal),
                        sub(x, normal),
                    ];
                    if start == 0.0f64 {
                        q[0] = ends[0];
                        q[3] = ends[3];
                    }
                    if i == n {
                        q[1] = ends[1];
                        q[2] = ends[2];
                    }
                    profiled_wall(
                        s,
                        neighbors,
                        query.as_deref_mut(),
                        w,
                        profile,
                        q,
                        base,
                        start,
                        a,
                        0.0f64,
                        1000000.0f64,
                        left,
                        right,
                    );
                }
                if !o.is_null() {
                    let sill: f64 = base + num(o, c"sill".as_ptr().cast_mut());
                    let top: f64 = sill + num(o, c"height".as_ptr().cast_mut());
                    let q: [V; 4] = [
                        add(y, normal),
                        add(z, normal),
                        sub(z, normal),
                        sub(y, normal),
                    ];
                    profiled_wall(
                        s,
                        neighbors,
                        query.as_deref_mut(),
                        w,
                        profile,
                        q,
                        base,
                        a,
                        b,
                        0.0f64,
                        sill - base,
                        left,
                        right,
                    );
                    profiled_wall(
                        s,
                        neighbors,
                        query.as_deref_mut(),
                        w,
                        profile,
                        q,
                        base,
                        a,
                        b,
                        top - base,
                        1000000.0f64,
                        left,
                        right,
                    );
                    if query.is_none()
                        && !flag(o, c"masonryCut".as_ptr().cast_mut())
                        && (object_visible(
                            (*s).plan,
                            o,
                            if (is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"window".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                c"windows".as_ptr().cast_mut()
                            } else {
                                c"doors".as_ptr().cast_mut()
                            },
                            true,
                        ) as i32)
                            != 0
                    {
                        let solid: bool = (*s).section_solid;
                        (*s).section_solid = false;
                        scene_part(
                            s,
                            o,
                            if (is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"window".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                c"windows".as_ptr().cast_mut()
                            } else {
                                c"doors".as_ptr().cast_mut()
                            },
                        );
                        opening_model(s, o, w, sill);
                        scene_part(s, w, c"walls".as_ptr().cast_mut());
                        (*s).section_solid = solid;
                    }
                }
                start = b;
            }
            i += 1;
        }
    }
    drop(insets);
}

/// # Safety
/// The scene library and any detected room and wall links must be live
/// throughout this synchronous query. The profile borrows only this wall.
pub(crate) unsafe fn visible_region_area(
    lib: Library,
    drawing: PlanRef<'_>,
    region: PlanRef<'_>,
    faces: *mut Faces,
    profile: &[Rise],
) -> f64 {
    let walls = drawing.field(c"walls");
    let wall = walls.find_id(region.text(c"wallId"));
    if !is_region_wall(wall) || wall.is(c"kind", c"slab-footing") {
        return 0.;
    }
    let level = drawing.field(c"levels").find_id(wall.text(c"levelId"));
    let mut query = WallQuery {
        region: region.as_ptr().cast_mut(),
        ..WallQuery::default()
    };
    let mut scene = Scene {
        lib,
        plan: drawing.as_ptr().cast_mut(),
        level: level.as_ptr().cast_mut(),
        faces,
        ..Scene::default()
    };
    // This uses the same clipping as the 3D wall. The local scene and
    // query cannot escape the call or outlive their borrowed geometry.
    let geometry = unsafe { SceneGeometry::bind(std::ptr::NonNull::from(&mut scene), false) };
    unsafe {
        wall_model(
            geometry.as_ptr(),
            WallSet::all(walls),
            Some(&mut query),
            wall.as_ptr().cast_mut(),
            level.num(c"elevation"),
            0.,
            profile,
        )
    };
    query.area
}

/// # Safety
/// Supply a readable drawing, region, library and detection graph.
/// A nonempty profile must have at least n initialized rises.
#[no_mangle]
pub unsafe extern "C" fn wall_region_area(
    lib: Library,
    p: *mut Json,
    region: *mut Json,
    faces: *mut Faces,
    profile: Profiles,
) -> f64 {
    unsafe {
        visible_region_area(
            lib,
            PlanRef::from_raw(p),
            PlanRef::from_raw(region),
            faces,
            rise_slice(profile),
        )
    }
}

pub(crate) fn plane_openings(plane: PlanRef<'_>) -> PlanRef<'_> {
    let holes = plane.field(c"holes");
    if holes.count() != 0 {
        holes
    } else {
        plane.field(c"cutouts")
    }
}

/// # Safety
/// The plane is readable. Its owner also owns the returned array.
#[no_mangle]
pub unsafe extern "C" fn roof_openings(plane: *mut Json) -> *mut Json {
    plane_openings(unsafe { PlanRef::from_raw(plane) })
        .as_ptr()
        .cast_mut()
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CutEdge {
    pub a: V,
    pub b: V,
    pub ring: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Crossing {
    pub mid: f64,
    pub x0: f64,
    pub x1: f64,
    pub ring: i32,
}
/// Orders crossings left to right along a sweep row. `total_cmp` keeps the
/// order total even for NaN positions, so sorting can never panic.
fn crossing_order(a: &Crossing, b: &Crossing) -> std::cmp::Ordering {
    a.mid.total_cmp(&b.mid)
}

fn x_at(e: CutEdge, y: f64) -> f64 {
    return e.a.x + (e.b.x - e.a.x) * ((y - e.a.y) / (e.b.y - e.a.y));
}

fn shear(q: V) -> f64 {
    return q.y + q.x * 0.23716349f64;
}

/// Corners of a strip between two crossings, moved back out of the sheared
/// sweep space.
fn strip_corners(left: Crossing, right: Crossing, y0: f64, y1: f64) -> [V; 4] {
    [
        V { x: left.x0, y: y0 },
        V { x: right.x0, y: y0 },
        V { x: right.x1, y: y1 },
        V { x: left.x1, y: y1 },
    ]
    .map(|q| V {
        y: q.y - shear(v(q.x, 0.0)),
        ..q
    })
}

fn strip_faces(
    points: [V; 4],
    widths: [f64; 2],
    depth: f64,
    mut height: impl FnMut(V) -> f64,
    rgb: u32,
    under: u32,
    mut emit: impl FnMut([V3; 3], u32),
) {
    let a = points.map(|p| xyz(p, height(p)));
    let b = a.map(|p| V3 {
        y: p.y - depth,
        ..p
    });
    if widths[0] > 1e-8 {
        emit([a[0], a[1], a[2]], rgb);
        emit([b[2], b[1], b[0]], under);
    }
    if widths[1] > 1e-8 {
        emit([a[2], a[3], a[0]], rgb);
        emit([b[0], b[3], b[2]], under);
    }
    for (i, j) in [(1, 2), (3, 0)] {
        for tri in quad_triangles(a[i], b[i], b[j], a[j]) {
            emit(tri, rgb);
        }
    }
}

const MAX_PLANES: usize = 96;
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct HeightPlane {
    pub slope: V,
    pub offset: f64,
    pub zone: i32,
}
/// The surfaces that limit one sloped or dropped ceiling, and where its
/// facets are reported.
struct Envelope<'a> {
    holes: i32,
    low: f64,
    rises: Option<&'a mut Vec<Rise>>,
    /// Room outline, with the detected side index of every edge.
    ring: &'a [V],
    sides: &'a [i32],
    edges: &'a [Stretch],
    level: f64,
    emit: bool,
    measure: Option<&'a mut RoomMeasure>,
    /// At most [`MAX_PLANES`] height planes.
    planes: Vec<HeightPlane>,
}

impl Envelope<'_> {
    /// Two slots stay free for the fallback slopes of the room itself.
    fn full(&self) -> bool {
        self.planes.len() >= MAX_PLANES - 2
    }
}

/// The first side of `ring` that both `x` and `y` lie on.
fn side_holding(ring: &[V], x: V, y: V) -> Option<usize> {
    (0..ring.len()).find(|&j| {
        let a = ring[j];
        let b = ring[(j + 1) % ring.len()];
        !(dist(closest(x, a, b), x) > 0.0001 || dist(closest(y, a, b), y) > 0.0001)
    })
}

/// # Safety
/// Same contract as [`tri`]; every wall in `env` must be live.
unsafe fn ceiling_facet(
    s: *mut Scene,
    env: &mut Envelope<'_>,
    pts: &[V],
    plane: HeightPlane,
    thickness: f64,
    rgb: u32,
) {
    if pts.len() < 3 {
        return;
    }
    let level = env.level;
    if let Some(measure) = env.measure.as_deref_mut() {
        measure.board += fabs(outline_area(pts)) * hypot(1.0f64, length(plane.slope));
        for &p in pts {
            measure.peak = fmax(measure.peak, (plane.offset + dot(p, plane.slope)) - level);
        }
    }
    if let Some(rises) = env.rises.as_deref_mut() {
        for (i, &x) in pts.iter().enumerate() {
            let y = pts[(i + 1) % pts.len()];
            if dist(x, y) < 1e-06f64 {
                continue;
            }
            let Some(j) = side_holding(env.ring, x, y) else {
                continue;
            };
            let Some(&side) = env.sides.get(j) else {
                continue;
            };
            let Some(e) = side_stretch(env.edges, side) else {
                continue;
            };
            let w = e.wall;
            let fixed = [c"railing", c"deck-railing", c"divider", c"half"]
                .iter()
                .any(|kind| is(w, c"kind".as_ptr().cast_mut(), kind.as_ptr().cast_mut()));
            if !get(w, c"heightB".as_ptr().cast_mut()).is_null() || fixed {
                continue;
            }
            let origin = pt(w, c"a".as_ptr().cast_mut());
            let axis = unit(vec(w));
            let (a0, b0) = (env.ring[j], env.ring[(j + 1) % env.ring.len()]);
            let (a, b) = if side & 1 != 0 {
                (e.b, e.a)
            } else {
                (e.a, e.b)
            };
            // The ends of the wall stretch stand in for room corners.
            let position = |p: V| {
                let on_wall = if dist(p, a0) < 0.0001f64 {
                    a
                } else if dist(p, b0) < 0.0001f64 {
                    b
                } else {
                    p
                };
                dot(sub(on_wall, origin), axis)
            };
            wall_rise(
                rises,
                w,
                position(x),
                position(y),
                (plane.offset - level) + dot(x, plane.slope),
                (plane.offset - level) + dot(y, plane.slope),
            );
        }
    }
    if !env.emit {
        return;
    }
    let mut a: Vec<V3> = Vec::with_capacity(pts.len());
    let mut b: Vec<V3> = Vec::with_capacity(pts.len());
    for (k, &p) in pts.iter().enumerate() {
        let z: f64 = plane.offset + dot(p, plane.slope);
        a.push(xyz(p, z));
        b.push(xyz(p, z + thickness));
        if k >= 2 {
            tri(s, a[0], a[k - 1], a[k], rgb);
            tri(s, b[0], b[k], b[k - 1], rgb);
        }
    }
    for k in 0..pts.len() {
        let j = (k + 1) % pts.len();
        quad(s, a[k], b[k], b[j], a[j], rgb);
    }
}

// Each strip has a constant set of overlying roofs and floors. Clip their
// planes against one another so ridges and changes of height stay sharp.

/// # Safety
/// Same contract as [`ceiling_facet`].
unsafe fn envelope_strip(
    s: *mut Scene,
    env: &mut Envelope<'_>,
    state: &[bool],
    left: Crossing,
    right: Crossing,
    y0: f64,
    y1: f64,
    depth: f64,
    rgb: u32,
) {
    let corners = strip_corners(left, right, y0, y1);
    let base: HeightPlane = HeightPlane {
        slope: V::default(),
        offset: env.low,
        zone: 0,
    };
    let active: Vec<HeightPlane> = env
        .planes
        .iter()
        .copied()
        .filter(|p| {
            p.zone == 0 || usize::try_from(p.zone).ok().and_then(|z| state.get(z)) == Some(&true)
        })
        .collect();
    if active.is_empty() {
        ceiling_facet(s, env, &corners, base, depth, rgb);
        return;
    }
    for (k, &best) in active.iter().enumerate() {
        let mut a: [V; 200] = [V::default(); 200];
        let mut b: [V; 200] = [V::default(); 200];
        let mut n: usize = 4;
        a[..4].copy_from_slice(&corners);
        for (j, other) in active.iter().enumerate() {
            if n < 3 {
                break;
            }
            if k == j {
                continue;
            }
            let normal: V = sub(other.slope, best.slope);
            let delta: f64 = best.offset - other.offset;
            if length(normal) < 1e-09f64 {
                if delta > 1e-07f64 || (fabs(delta) <= 1e-07f64 && j < k) {
                    n = 0;
                }
                continue;
            }
            n = clip_into(&a[..n], normal, delta, &mut b);
            a[..n].copy_from_slice(&b[..n]);
        }
        if n < 3 {
            continue;
        }
        if length(best.slope) < 1e-09f64 {
            ceiling_facet(
                s,
                env,
                &a[..n],
                if best.offset < base.offset {
                    base
                } else {
                    best
                },
                depth,
                rgb,
            );
            continue;
        }
        let m = clip_into(&a[..n], best.slope, base.offset - best.offset, &mut b);
        ceiling_facet(s, env, &b[..m], best, depth, rgb);
        let m = clip_into(
            &a[..n],
            mul(best.slope, -1i32 as f64),
            best.offset - base.offset,
            &mut b,
        );
        ceiling_facet(s, env, &b[..m], base, depth, rgb);
    }
}

/// One horizontal strip found by [`sweep_rings`].
enum Strip<'a> {
    /// A strip under an envelope. `state` flags the rings that cover it.
    Envelope {
        state: &'a [bool],
        left: Crossing,
        right: Crossing,
        y0: f64,
        y1: f64,
    },
    /// A filled strip of the sheet between two crossings.
    Fill {
        left: Crossing,
        right: Crossing,
        y0: f64,
        y1: f64,
    },
}

/// Most sweep rows one sheet may produce before cutting gives up.
const BAND_LIMIT: usize = 8192;

/// Sweeps sheared rings row by row and reports each strip in order.
///
/// Ring 0 is the outline; holes carry their hole index plus one, and
/// `state_len` must exceed every ring number. With `envelope_holes` the
/// sweep reports envelope strips, and only holes up to that number block.
/// Returns the filled area, or -1 when there is nothing to cut (no hole
/// overlaps and no envelope) or the row limit is reached.
fn sweep_rings(
    rings: &[(i32, &[V])],
    outline_len: usize,
    envelope_holes: Option<i32>,
    state_len: usize,
    strip: &mut dyn FnMut(Strip<'_>),
) -> f64 {
    let mut edges: Vec<CutEdge> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for &(ring, pts) in rings {
        let Some(&last) = pts.last() else {
            continue;
        };
        let mut a = last;
        a.y = shear(a);
        for &p in pts {
            let mut b = p;
            b.y = shear(b);
            ys.push(b.y);
            if fabs(a.y - b.y) > 1e-10f64 {
                edges.push(CutEdge { a, b, ring });
            }
            a = b;
        }
    }
    if ys.len() == outline_len && envelope_holes.is_none() {
        return -1.0;
    }
    for (i, &a) in edges.iter().enumerate() {
        for &b in &edges[..i] {
            if a.ring == b.ring {
                continue;
            }
            let u: V = sub(a.b, a.a);
            let d: V = sub(b.b, b.a);
            let delta: V = sub(b.a, a.a);
            let det: f64 = cross(u, d);
            if fabs(det) < 1e-10f64 {
                continue;
            }
            let x: f64 = cross(delta, d) / det;
            let y: f64 = cross(delta, u) / det;
            if x > 0.0f64 && x < 1.0f64 && y > 0.0f64 && y < 1.0f64 {
                if ys.len() >= BAND_LIMIT {
                    return -1.0;
                }
                ys.push(a.a.y + x * u.y);
            }
        }
    }
    ys.sort_by(f64::total_cmp);
    let mut area: f64 = 0.0;
    let mut hits: Vec<Crossing> = Vec::with_capacity(edges.len());
    let mut state: Vec<bool> = vec![false; state_len];
    for row in ys.windows(2) {
        let (y0, y1) = (row[0], row[1]);
        let mid: f64 = (y0 + y1) / 2.0f64;
        if y1 - y0 < 1e-08f64 {
            continue;
        }
        hits.clear();
        hits.extend(
            edges
                .iter()
                .filter(|e| (e.a.y > mid) != (e.b.y > mid))
                .map(|&e| Crossing {
                    mid: x_at(e, mid),
                    x0: x_at(e, y0),
                    x1: x_at(e, y1),
                    ring: e.ring,
                }),
        );
        hits.sort_by(crossing_order);
        state.fill(false);
        let mut blocked: i32 = 0;
        let mut left = Crossing::default();
        let mut i = 0;
        while i < hits.len() {
            let h = hits[i];
            let before = state[0] && blocked == 0;
            if envelope_holes.is_some() && before && h.mid - left.mid > 1e-08f64 {
                strip(Strip::Envelope {
                    state: &state,
                    left,
                    right: h,
                    y0,
                    y1,
                });
            }
            loop {
                let ring = hits[i].ring;
                i += 1;
                let covered = &mut state[ring as usize];
                *covered = !*covered;
                if ring != 0 && envelope_holes.map_or(true, |holes| ring <= holes) {
                    blocked += if *covered { 1 } else { -1 };
                }
                if !(i < hits.len() && fabs(hits[i].mid - h.mid) < 1e-08f64) {
                    break;
                }
            }
            let after = state[0] && blocked == 0;
            if (!before || envelope_holes.is_some()) && after {
                left = h;
            }
            if before && !after && envelope_holes.is_none() {
                area += (h.mid - left.mid) * (y1 - y0);
                strip(Strip::Fill {
                    left,
                    right: h,
                    y0,
                    y1,
                });
            }
        }
    }
    area
}

/// The source indices of cuts matter to ceiling envelopes, even for
/// empty rings and ones outside the sheet. Keep the original numbering.
/// Only cuts that can affect the sheet need point buffers.
pub(crate) struct SheetProfile<'a> {
    outline: &'a [V],
    bounds: Bounds,
    cuts: Vec<(i32, std::borrow::Cow<'a, [V]>)>,
    count: usize,
    remaining: Option<usize>,
}

impl<'a> SheetProfile<'a> {
    const LIMIT: usize = 2048;

    pub(crate) fn new(outline: &'a [V]) -> Self {
        Self {
            outline,
            bounds: Bounds::default(),
            cuts: Vec::new(),
            count: 0,
            remaining: Self::LIMIT
                .checked_sub(outline.len())
                .filter(|_| outline.len() >= 3),
        }
    }
    fn include(&mut self, n: usize, read: impl FnOnce() -> std::borrow::Cow<'a, [V]>) {
        self.remaining = self
            .remaining
            .and_then(|k| k.checked_sub(n))
            .filter(|_| self.count < Self::LIMIT);
        if self.remaining.is_none() {
            return;
        }
        self.count += 1;
        if n < 3 {
            return;
        }
        if !self.bounds.valid {
            for &p in self.outline {
                grow(&mut self.bounds, p);
            }
        }
        let points = read();
        let mut b = Bounds::default();
        for &p in points.iter() {
            grow(&mut b, p);
        }
        if !b.valid
            || b.hi.x <= self.bounds.lo.x
            || b.hi.y <= self.bounds.lo.y
            || b.lo.x >= self.bounds.hi.x
            || b.lo.y >= self.bounds.hi.y
        {
            return;
        }
        self.cuts.push((self.count as i32, points));
    }

    pub(crate) fn openings<'p>(mut self, holes: impl Iterator<Item = PlanRef<'p>>) -> Self {
        for ring in holes {
            self.include(ring.count() as usize, || {
                std::borrow::Cow::Owned(ring_vec(ring))
            });
            if self.remaining.is_none() {
                break;
            }
        }
        self
    }

    pub(crate) fn cut(&mut self, points: &'a [V]) {
        self.include(points.len(), || std::borrow::Cow::Borrowed(points));
    }

    fn sweep(&self, envelope_holes: Option<i32>, emit: &mut dyn FnMut(Strip<'_>)) -> f64 {
        if self.remaining.is_none() || (envelope_holes.is_none() && self.count == 0) {
            return -1.;
        }
        let mut rings = Vec::with_capacity(1 + self.cuts.len());
        rings.push((0, self.outline));
        rings.extend(self.cuts.iter().map(|(i, p)| (*i, p.as_ref())));
        sweep_rings(
            &rings,
            self.outline.len(),
            envelope_holes,
            self.count + 1,
            emit,
        )
    }

    pub(crate) fn area(&self) -> f64 {
        let cut = self.sweep(None, &mut |_| {});
        if cut < 0. {
            outline_area(self.outline).abs()
        } else {
            cut
        }
    }
}

/// Cuts holes out of a sheet, or fills it under an envelope, and emits the
/// strips. Returns the cut area, or -1 when the caller should fall back to
/// a plain slab.
///
/// # Safety
/// The scene must be null or have a live triangle sink. The optional
/// roof and ceiling envelope must be readable for the pass.
unsafe fn sweep_sheet(
    s: *mut Scene,
    profile: &SheetProfile<'_>,
    top: f64,
    depth: f64,
    roof: *mut Json,
    rgb: u32,
    mut field0: Option<&mut Envelope<'_>>,
) -> f64 {
    let under = under_material(s, roof, rgb);
    let envelope_holes = field0.as_deref().map(|env| env.holes);
    profile.sweep(envelope_holes, &mut |strip| match strip {
        Strip::Envelope {
            state,
            left,
            right,
            y0,
            y1,
        } => {
            if let Some(env) = field0.as_deref_mut() {
                // SAFETY: the caller guarantees the scene and walls are live.
                unsafe { envelope_strip(s, env, state, left, right, y0, y1, depth, rgb) }
            }
        }
        Strip::Fill {
            left,
            right,
            y0,
            y1,
        } => {
            if !s.is_null() {
                // SAFETY: `s` is non-null here and live by the contract.
                strip_faces(
                    strip_corners(left, right, y0, y1),
                    [right.x0 - left.x0, right.x1 - left.x1],
                    depth,
                    |p| {
                        if roof.is_null() {
                            top
                        } else {
                            unsafe { roof_z(roof, p) }
                        }
                    },
                    rgb,
                    under,
                    |[a, b, c], color| unsafe { tri(s, a, b, c, color) },
                );
            }
        }
    })
}

/// # Safety
/// The scene has a live triangle sink and the optional roof is readable.
unsafe fn draw_sheet(
    s: *mut Scene,
    profile: &SheetProfile<'_>,
    top: f64,
    depth: f64,
    roof: *mut Json,
    rgb: u32,
) {
    let previous = (*s).section_solid;
    (*s).cut_index += 1;
    (*s).section_solid = depth > 0.001;
    if sweep_sheet(s, profile, top, depth, roof, rgb, None) < 0. {
        slab(s, profile.outline, top, depth, roof, rgb);
    }
    (*s).section_solid = previous;
}

/// # Safety
/// Same drawing contract as draw_sheet. The native cuts must be
/// readable until the profile has been prepared.
unsafe fn surface(
    s: *mut Scene,
    pts: &[V],
    top: f64,
    depth: f64,
    roof: *mut Json,
    rgb: u32,
    holes: *mut Json,
) {
    let profile = SheetProfile::new(pts).openings(unsafe { PlanRef::from_raw(holes) }.children());
    unsafe { draw_sheet(s, &profile, top, depth, roof, rgb) }
}

pub(crate) fn ring_vec(ring: PlanRef<'_>) -> Vec<V> {
    ring.children().map(PlanRef::xy).collect()
}

pub(crate) fn cut_area(ring: PlanRef<'_>, cuts: PlanRef<'_>) -> f64 {
    if !(3..=8192).contains(&ring.count()) {
        return 0.;
    }
    let points = ring_vec(ring);
    SheetProfile::new(&points).openings(cuts.children()).area()
}

/// # Safety
/// Both nodes are null or readable during the calculation.
#[no_mangle]
pub unsafe extern "C" fn sheet_area(ring: *mut Json, cuts: *mut Json) -> f64 {
    unsafe { cut_area(PlanRef::from_raw(ring), PlanRef::from_raw(cuts)) }
}

pub(crate) fn plane_footprint_area(plane: PlanRef<'_>) -> f64 {
    let points = ring_vec(plane.field(c"outline"));
    SheetProfile::new(&points)
        .openings(plane_openings(plane).children())
        .area()
}

/// # Safety
/// The plane is null or readable during the calculation.
#[no_mangle]
pub unsafe extern "C" fn roof_footprint_area(r: *mut Json) -> f64 {
    plane_footprint_area(unsafe { PlanRef::from_raw(r) })
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StairModel {
    pub s: *mut Scene,
    pub o: *mut Json,
    pub wood: u32,
    pub side: u32,
    pub trim: u32,
    pub carpet: u32,
    pub base: f64,
}
/// Faces of a beam whose top runs from `from` to `to` and whose depth runs
/// from `ha` to `hb`, in emit order: four sides, the top, the bottom.
fn taper_faces(a: V, b: V, from: f64, to: f64, w: f64, ha: f64, hb: f64) -> [[V3; 4]; 6] {
    let offset = mul(perp(unit(sub(b, a))), w / 2.0);
    let upper = [
        xyz(add(a, offset), from),
        xyz(sub(a, offset), from),
        xyz(sub(b, offset), to),
        xyz(add(b, offset), to),
    ];
    let lower: [V3; 4] = std::array::from_fn(|i| V3 {
        y: upper[i].y - fmax(0.0, if i < 2 { ha } else { hb }),
        ..upper[i]
    });
    let side = |i: usize| {
        let j = (i + 1) % 4;
        [upper[i], upper[j], lower[j], lower[i]]
    };
    [
        side(0),
        side(1),
        side(2),
        side(3),
        upper,
        [lower[3], lower[2], lower[1], lower[0]],
    ]
}

unsafe fn tapered_beam(
    s: *mut Scene,
    a: V,
    b: V,
    from: f64,
    to: f64,
    w: f64,
    ha: f64,
    hb: f64,
    rgb: u32,
) {
    if dist(a, b) < 1e-05f64 || fmax(ha, hb) < 1e-05f64 {
        return;
    }
    if (*s).section_solid {
        (*s).cut_index += 1;
    }
    for [p0, p1, p2, p3] in taper_faces(a, b, from, to, w, ha, hb) {
        quad(s, p0, p1, p2, p3, rgb);
    }
}

unsafe fn pitched_beam(s: *mut Scene, a: V, b: V, from: f64, to: f64, w: f64, h: f64, rgb: u32) {
    tapered_beam(s, a, b, from, to, w, h, h, rgb);
}

fn lower_rail(r: RailRun, t: f64) -> f64 {
    return if (r.follows as i32) != 0 {
        (r.lower_a + (r.lower_b - r.lower_a) * t)
    } else {
        (-(1e+300f64 as f32) as f64)
    };
}

unsafe fn rail_crossbar(s: *mut Scene, r: RailRun, above: f64, width: f64, height: f64, rgb: u32) {
    let mut a: V = r.a;
    let mut b: V = r.b;
    if r.follows {
        let low: f64 = (r.za + above) - height;
        if fmin(r.lower_a, r.lower_b) >= low {
            return;
        }
        if fmax(r.lower_a, r.lower_b) > low {
            let mid: V = add(
                a,
                mul(sub(b, a), (low - r.lower_a) / (r.lower_b - r.lower_a)),
            );
            if r.lower_a > low {
                a = mid;
            } else {
                b = mid;
            }
        }
    }
    pitched_beam(s, a, b, r.za + above, r.zb + above, width, height, rgb);
}

unsafe fn rail_panel(
    s: *mut Scene,
    r: RailRun,
    mut a: f64,
    b: f64,
    top: f64,
    bottom: f64,
    width: f64,
    rgb: u32,
) {
    let d: V = sub(r.b, r.a);
    let dz: f64 = r.zb - r.za;
    if (r.follows as i32) != 0 && fabs(r.lower_b - r.lower_a) > 0.0001f64 {
        let mid: f64 = ((r.za + bottom) - r.lower_a) / (r.lower_b - r.lower_a);
        if mid > a + 1e-06f64 && mid < b - 1e-06f64 {
            rail_panel(s, r, a, mid, top, bottom, width, rgb);
            a = mid;
        }
    }
    let ha: f64 = top + r.za + dz * a;
    let hb: f64 = top + r.za + dz * b;
    tapered_beam(
        s,
        add(r.a, mul(d, a)),
        add(r.a, mul(d, b)),
        ha,
        hb,
        width,
        ha - fmax(bottom + r.za + dz * a, lower_rail(r, a)),
        hb - fmax(bottom + r.za + dz * b, lower_rail(r, b)),
        rgb,
    );
}

pub(crate) fn rail_finish_name<'a>(
    owner: PlanRef<'a>,
    style: &std::ffi::CStr,
) -> &'a std::ffi::CStr {
    let custom = owner.text(c"railingMaterial");
    if !custom.is_empty() {
        return custom;
    }
    if matches!(style.to_bytes(), b"metal" | b"glass" | b"cable") && !owner.is(c"kind", c"porch") {
        c"metal-black"
    } else {
        c"trim-white"
    }
}

#[no_mangle]
pub unsafe extern "C" fn deck_rail_material(o: *mut Json, style: *mut i8) -> *mut i8 {
    // SAFETY: style is optional terminated text. The result belongs to the owner or is static.
    let style = if style.is_null() {
        c""
    } else {
        unsafe { std::ffi::CStr::from_ptr(style) }
    };
    rail_finish_name(unsafe { PlanRef::from_raw(o) }, style)
        .as_ptr()
        .cast_mut()
}

unsafe fn deck_infill(
    s: *mut Scene,
    o: *mut Json,
    a: V,
    b: V,
    base: f64,
    top: f64,
    style: *mut i8,
) {
    let len: f64 = dist(a, b);
    if len < 1.0f64 || top - base <= 6.5f64 {
        return;
    }
    let u: V = unit(sub(b, a));
    if strcmp(style, c"glass".as_ptr().cast_mut()) == 0 {
        let mut pane: Scene = *s;
        if !(*s).glass.is_null() {
            pane.triangle = (*s).glass;
        }
        beam(
            &raw mut pane,
            add(a, mul(u, 0.5f64)),
            sub(b, mul(u, 0.5f64)),
            0.5f64,
            base + 4.0f64,
            top - 2.5f64,
            plan_color(
                (*s).lib,
                (*s).plan,
                c"glass-clear".as_ptr().cast_mut(),
                11521498u32,
            ),
        );
        return;
    }
    if strcmp(style, c"cable".as_ptr().cast_mut()) == 0 {
        let steel: u32 = plan_color(
            (*s).lib,
            (*s).plan,
            c"metal-stainless".as_ptr().cast_mut(),
            13225166u32,
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < 100 {
                {
                    let z: f64 = base + 7.5f64 + ((3 * i) as f64);
                    if z >= top - 3.0f64 {
                        break 'cycle1;
                    }
                    beam(s, a, b, 0.25f64, z, z + 0.25f64, steel);
                }
                i += 1;
            }
        }
        return;
    }
    let metal: bool = strcmp(style, c"metal".as_ptr().cast_mut()) == 0;
    let paint: u32 = surface_finish(
        s,
        o,
        c"balusters".as_ptr().cast_mut(),
        if (metal as i32) != 0 {
            c"metal-black".as_ptr().cast_mut()
        } else {
            deck_rail_material(o, style)
        },
        15986919u32,
    );
    if strcmp(style, c"horizontal".as_ptr().cast_mut()) == 0 {
        {
            let mut i: i32 = 0;
            'cycle2: while i < 60 {
                {
                    let z: f64 = base + 6.5f64 + ((5 * i) as f64);
                    if z + 3.5f64 >= top - 2.0f64 {
                        break 'cycle2;
                    }
                    beam(s, a, b, 0.75f64, z, z + 3.5f64, paint);
                }
                i += 1;
            }
        }
        return;
    }
    let size: f64 = if (metal as i32) != 0 { 0.75f64 } else { 1.5f64 };
    let n: i32 = clamp(
        round(len / (if (metal as i32) != 0 { 4.5f64 } else { 5.5f64 })) - 1.0f64,
        1.0f64,
        4096.0f64,
    ) as i32;
    {
        let mut i: i32 = 1;
        while i <= n {
            {
                let c: V = add(a, mul(u, (len * (i as f64)) / ((n + 1) as f64)));
                beam(
                    s,
                    sub(c, mul(u, size * 0.5f64)),
                    add(c, mul(u, size * 0.5f64)),
                    size,
                    base + 5.0f64,
                    top - 1.5f64,
                    paint,
                );
            }
            i += 1;
        }
    }
}

unsafe fn deck_rail_model(s: *mut Scene, r: RailRun) {
    let len: f64 = dist(r.a, r.b);
    let height: f64 = clamp(r.height, 1.0f64, 300.0f64);
    let stairs: bool = r.step > 0.001f64;
    if len < 0.05f64 {
        return;
    }
    let o: *mut Json = r.owner;
    let u: V = unit(sub(r.b, r.a));
    let material: *mut i8 = deck_rail_material(o, r.style);
    let frame: u32 = surface_finish(s, o, c"railing".as_ptr().cast_mut(), material, 15986919u32);
    let spans: i32 = if r.columns != 0 {
        (r.columns - 1)
    } else {
        (r.posts + 1)
    };
    let size: f64 = if r.columns != 0 { 5.5f64 } else { 3.5f64 };
    pitched_beam(
        s,
        r.a,
        r.b,
        r.za + height,
        r.zb + height,
        if (stairs as i32) != 0 { 3.5f64 } else { 5.5f64 },
        1.5f64,
        frame,
    );
    if !stairs && !(strcmp(r.style, c"glass".as_ptr().cast_mut()) == 0) {
        beam(s, r.a, r.b, 3.5f64, r.za + 3.5f64, r.za + 5.0f64, frame);
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i <= spans {
            {
                let p: V = add(r.a, mul(u, (len * (i as f64)) / (spans as f64)));
                if !stairs && i < spans {
                    deck_infill(
                        s,
                        o,
                        add(p, mul(u, size * 0.5f64)),
                        add(p, mul(u, len / (spans as f64) - size * 0.5f64)),
                        r.za,
                        r.za + height,
                        r.style,
                    );
                }
                if r.columns != 0 || (i == 0 && !r.start) || (i == spans && !r.end) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let base: f64 = if i == spans { r.zb } else { r.za };
                beam(
                    s,
                    sub(p, mul(u, size * 0.5f64)),
                    add(p, mul(u, size * 0.5f64)),
                    size,
                    base - 0.5f64,
                    base + height + 1.0f64,
                    frame,
                );
            }
            i += 1;
        }
    }
    let metal: bool = strcmp(r.style, c"metal".as_ptr().cast_mut()) == 0;
    if !stairs || (!metal && !(strcmp(r.style, c"balusters".as_ptr().cast_mut()) == 0)) {
        return;
    }
    let paint: u32 = surface_finish(
        s,
        o,
        c"balusters".as_ptr().cast_mut(),
        if (metal as i32) != 0 {
            c"metal-black".as_ptr().cast_mut()
        } else {
            material
        },
        15986919u32,
    );
    let width: f64 = if (metal as i32) != 0 { 0.75f64 } else { 1.5f64 };
    let n: i32 = clamp(
        round(len / (if (metal as i32) != 0 { 4.5f64 } else { 5.5f64 })) - 1.0f64,
        1.0f64,
        4096.0f64,
    ) as i32;
    {
        let mut i: i32 = 1;
        'cycle2: while i <= n {
            {
                let t: f64 = (i as f64) / ((n + 1) as f64);
                let d: f64 = t * len - 2.25f64;
                if d < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let c: V = add(r.a, mul(u, len * t));
                let base: f64 = fmax(r.zb, r.za - (floor(d / 11.0f64) + 1.0f64) * r.step);
                let top: f64 = (r.za + height + (r.zb - r.za) * t) - 1.5f64;
                if top > base + 2.0f64 {
                    beam(
                        s,
                        sub(c, mul(u, width * 0.5f64)),
                        add(c, mul(u, width * 0.5f64)),
                        width,
                        base,
                        top,
                        paint,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn rail_model(s: *mut Scene, r: RailRun) {
    let o: *mut Json = r.owner;
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"deck-railing".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"deck".as_ptr().cast_mut()) as i32) != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"porch".as_ptr().cast_mut()) as i32) != 0
    {
        deck_rail_model(s, r);
        return;
    }
    let glass: bool = strcmp(r.style, c"glass".as_ptr().cast_mut()) == 0;
    let solid: bool = strcmp(r.style, c"solid".as_ptr().cast_mut()) == 0 && !r.wall;
    let cable: bool = strcmp(r.style, c"cable".as_ptr().cast_mut()) == 0;
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let h: f64 = clamp(r.height, 1.0f64, 300.0f64);
    let w: f64 = clamp(
        number(o, c"handrailWidth".as_ptr().cast_mut(), 2.5f64),
        0.5f64,
        24.0f64,
    );
    let depth: f64 = clamp(
        number(o, c"handrailHeight".as_ptr().cast_mut(), 1.75f64),
        0.5f64,
        h,
    );
    let post: f64 = rail_post_width(o);
    let picket: f64 = clamp(
        number(o, c"balusterWidth".as_ptr().cast_mut(), 1.25f64),
        0.25f64,
        10.0f64,
    );
    let angle: f64 = atan2(r.b.y - r.a.y, r.b.x - r.a.x);
    let len: f64 = dist(r.a, r.b);
    let paint: u32 = (if (spiral as i32) != 0 {
        2434341
    } else {
        16118763
    }) as u32;
    let hand: u32 = finish(s, o, c"rail".as_ptr().cast_mut(), 12093530u32);
    let baluster: u32 = finish(
        s,
        o,
        c"baluster".as_ptr().cast_mut(),
        if (cable as i32) != 0 {
            13225166u32
        } else {
            paint
        },
    );
    let posts: u32 = finish(s, o, c"newel".as_ptr().cast_mut(), paint);
    let panel: u32 = finish(
        s,
        o,
        c"panel".as_ptr().cast_mut(),
        if (glass as i32) != 0 {
            11521498u32
        } else {
            finish(s, o, c"left".as_ptr().cast_mut(), paint)
        },
    );
    if solid {
        let width: f64 = clamp(
            number(o, c"thickness".as_ptr().cast_mut(), 4.5f64),
            1.0f64,
            48.0f64,
        );
        rail_panel(
            s,
            r,
            0.0f64,
            1.0f64,
            h - 1.5f64,
            (if r.step > 0.0f64 { (-10i32) } else { 0 }) as f64,
            width,
            panel,
        );
        pitched_beam(
            s,
            r.a,
            r.b,
            r.za + h,
            r.zb + h,
            width + 1.5f64,
            1.5f64,
            hand,
        );
        return;
    }
    pitched_beam(s, r.a, r.b, r.za + h, r.zb + h, w, depth, hand);
    if r.wall {
        return;
    }
    let low: f64 = (if (((r.guard as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        && fabs(r.za - r.zb) < 0.001f64)
    {
        3.5f64
    } else {
        0.0f64
    });
    if low != 0.0 {
        rail_crossbar(s, r, low, 2.5f64, 1.5f64, hand);
    }
    let d: V = sub(r.b, r.a);
    let dz: f64 = r.zb - r.za;
    {
        let mut j: i32 = 0;
        'cycle1: while j <= r.posts + 1 {
            {
                let t: f64 = (j as f64) / ((r.posts + 1) as f64);
                let bottom: f64 = r.za + dz * t;
                if ((glass as i32) != 0 && j < r.posts + 1) {
                    let gap: f64 = (post * 0.5f64 + 0.25f64) / len;
                    let a: f64 = t + gap;
                    let b: f64 = (t + 1.0f64 / ((r.posts + 1) as f64)) - gap;
                    if b > a {
                        let mut front: Scene = *s;
                        if !(*s).glass.is_null() {
                            front.triangle = (*s).glass;
                        }
                        rail_panel(
                            &raw mut front,
                            r,
                            a,
                            b,
                            h - depth - 1.0f64,
                            fmax(low, 2.0f64) + 1.0f64,
                            0.5f64,
                            panel,
                        );
                    }
                }
                if (j == 0 && !r.start) || (j == r.posts + 1 && !r.end) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let q = footprint_points(add(r.a, mul(d, t)), angle, post, post);
                let foot: f64 = fmax(
                    bottom - (if j == 0 { r.step } else { 0.0f64 }),
                    lower_rail(r, t),
                );
                if foot < bottom + h {
                    block(s, q, foot, bottom + h + 3.0f64, posts, posts);
                }
            }
            j += 1;
        }
    }
    if (cable as i32) != 0
        || strcmp(r.style, c"middle".as_ptr().cast_mut()) == 0
        || strcmp(r.style, c"horizontal".as_ptr().cast_mut()) == 0
    {
        let start: f64 = fmax(low, 2.0f64);
        let span: f64 = h - depth - start;
        let n: i32 = if (cable as i32) != 0 {
            (clamp(floor(span / 3.0f64), 2.0f64, 32.0f64) as i32)
        } else {
            (if strcmp(r.style, c"middle".as_ptr().cast_mut()) == 0 {
                1
            } else {
                4
            })
        };
        let width: f64 = if (cable as i32) != 0 {
            0.25f64
        } else {
            fmax(0.5f64, w - 1.0f64)
        };
        {
            let mut i: i32 = 1;
            while i <= n {
                {
                    let ref_: f64 = start + (span * (i as f64)) / ((n + 1) as f64) + width * 0.5f64;
                    rail_crossbar(
                        s,
                        r,
                        ref_,
                        width,
                        width,
                        if (cable as i32) != 0 { baluster } else { hand },
                    );
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < r.pickets {
            {
                let t: f64 = ((i as f64) + 0.5f64) / (r.pickets as f64);
                let z: f64 = r.za + dz * t;
                let mut base: f64 = z + low;
                let nearest: i32 = round(t * ((r.posts + 1) as f64)) as i32;
                let paired: bool = (if nearest == 0 {
                    (r.start as i32)
                } else {
                    (if nearest == r.posts + 1 {
                        (r.end as i32)
                    } else {
                        1
                    })
                }) != 0;
                if ((paired as i32) != 0
                    && fabs(t - (nearest as f64) / ((r.posts + 1) as f64)) * len
                        < post * 0.5f64 + picket * 0.5f64)
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if r.step > 0.001f64 {
                    base = r.za + r.step * floor((t * dz) / r.step);
                }
                let q = footprint_points(add(r.a, mul(d, t)), angle, picket, picket);
                base = fmax(base, lower_rail(r, t));
                if base < (z + h) - depth {
                    block(s, q, base, (z + h) - depth, baluster, baluster);
                }
            }
            i += 1;
        }
    }
}

/// Draws a rail list, then frees it and leaves it empty.
///
/// # Safety
/// Same contract as [`tri`]; `rails` must own its heap array of runs.
unsafe fn render_rails(s: *mut Scene, rails: &mut RailList) {
    let taken = std::mem::take(rails);
    // SAFETY: the list owned its runs and is empty from here on.
    let runs = unsafe { NativeArray::new(taken.runs, taken.n) };
    let before: bool = (*s).section_solid;
    (*s).section_solid = true;
    for &r in runs.as_slice() {
        if !r.guard || object_visible((*s).plan, r.owner, c"stairs".as_ptr().cast_mut(), true) {
            rail_model(s, r);
        }
    }
    (*s).section_solid = before;
}

unsafe fn step_nose(
    s: *mut Scene,
    a: V,
    b: V,
    travel0: V,
    z: f64,
    thick: f64,
    nose: f64,
    wood: u32,
) {
    if nose <= 0.01f64 {
        return;
    }
    let offset: V = mul(travel0, -nose);
    let q: [V; 4] = [a, b, add(b, offset), add(a, offset)];
    block(s, q, z - thick, z, wood, wood);
}

unsafe extern "C" fn stair_piece(ctx: *mut c_void, t: *mut Tread) {
    let m: *mut StairModel = ctx as *mut StairModel;
    let o: *mut Json = (*m).o;
    let s: *mut Scene = (*m).s;
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let solid: bool = !flag(o, c"openRisers".as_ptr().cast_mut());
    let closed: bool = !option(o, c"openUnderneath".as_ptr().cast_mut(), true);
    let z: f64 = (*t).top;
    let h: f64 = (*t).step;
    let thick: f64 = clamp(
        number(o, c"treadThickness".as_ptr().cast_mut(), 1.0f64),
        0.125f64,
        8.0f64,
    );
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let nose: f64 = clamp(num(o, c"nosing".as_ptr().cast_mut()), 0.0f64, 3.0f64);
    let runner: f64 = clamp(num(o, c"runnerWidth".as_ptr().cast_mut()), 0.0f64, w);
    let a: V = mul(add((*t).front[0], (*t).front[1]), 0.5f64);
    let b: V = mul(add((*t).back[0], (*t).back[1]), 0.5f64);
    let axis: V = unit(sub(b, a));
    let across: V = unit(sub((*t).front[1], (*t).front[0]));
    if (*t).ramp {
        pitched_beam(s, a, b, z - h, z, w, 4.0f64, (*m).wood);
    } else {
        slab(
            s,
            // SAFETY: a tread holds `count` live outline points.
            unsafe { view((*t).points, (*t).count) },
            z,
            if ((*t).landing as i32) != 0 {
                6.0f64
            } else {
                thick
            },
            null_mut::<Json>(),
            (*m).wood,
        );
        if !(*t).landing {
            step_nose(
                s,
                (*t).front[0],
                (*t).front[1],
                axis,
                z,
                thick,
                nose,
                (*m).wood,
            );
            if solid {
                beam(
                    s,
                    (*t).front[0],
                    (*t).front[1],
                    0.75f64,
                    z - h,
                    z - thick,
                    (*m).side,
                );
            }
            if ((*t).last as i32) != 0 || ((*t).last_step as i32) != 0 {
                if !(*t).last || (option(o, c"nosingAtTop".as_ptr().cast_mut(), true) as i32) != 0 {
                    step_nose(
                        s,
                        (*t).back[0],
                        (*t).back[1],
                        axis,
                        z + h,
                        thick,
                        nose,
                        (*m).wood,
                    );
                }
                if (solid as i32) != 0
                    && (!(*t).last
                        || (option(o, c"riserAtTop".as_ptr().cast_mut(), true) as i32) != 0)
                {
                    beam(
                        s,
                        (*t).back[0],
                        (*t).back[1],
                        0.75f64,
                        z,
                        (z + h) - thick,
                        (*m).side,
                    );
                }
            }
        }
        if (solid as i32) != 0 && runner > 0.01f64 && !spiral {
            if (*t).landing {
                let mut inset: [V; 32] = [V::default(); 32];
                // SAFETY: a tread holds `count` live outline points.
                let ring = unsafe { view((*t).points, (*t).count) };
                // The helper refuses rings that do not fit the buffer.
                if offset_outline(ring, fmax(0.0f64, (w - runner) * 0.5f64), &mut inset) {
                    slab(
                        s,
                        &inset[..ring.len()],
                        z + 0.25f64,
                        0.25f64,
                        null_mut::<Json>(),
                        (*m).carpet,
                    );
                }
            } else {
                let shift: V = mul(axis, -nose);
                let mut center: V =
                    if (option(o, c"runnerTucked".as_ptr().cast_mut(), true) as i32) != 0 {
                        a
                    } else {
                        add(a, shift)
                    };
                beam(s, add(a, shift), b, runner, z, z + 0.25f64, (*m).carpet);
                let side: V = mul(across, runner * 0.5f64);
                center = sub(center, mul(axis, 0.5f64));
                beam(
                    s,
                    sub(center, side),
                    add(center, side),
                    0.25f64,
                    z - h,
                    z + 0.25f64,
                    (*m).carpet,
                );
            }
        }
    }
    if spiral {
        return;
    }
    if (*t).landing {
        if is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) {
            // SAFETY: a tread holds `count` live outline points, and nothing
            // edits the tread while its posts are drawn.
            for &p in unsafe { view((*t).points, (*t).count) } {
                let q = footprint_points(
                    add(p, mul(unit(sub(xy(o), p)), 3.0f64)),
                    num(o, c"rotation".as_ptr().cast_mut()),
                    3.5f64,
                    3.5f64,
                );
                block(s, q, (*m).base, z - 6.0f64, (*m).trim, (*m).trim);
            }
        }
        if closed {
            // SAFETY: a tread holds `count` live outline points.
            let ring = unsafe { view((*t).points, (*t).count) };
            for (i, &p) in ring.iter().enumerate() {
                beam(
                    s,
                    p,
                    ring[(i + 1) % ring.len()],
                    1.0f64,
                    (*m).base,
                    z - 6.0f64,
                    (*m).trim,
                );
            }
        }
        return;
    }
    let center: bool = (*t).flight != 0
        && (is(
            o,
            c"stringers".as_ptr().cast_mut(),
            c"center".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let above: f64 = number(o, c"stringerAbove".as_ptr().cast_mut(), 2.0f64);
    let below: f64 = number(o, c"stringerBelow".as_ptr().cast_mut(), 11.0f64);
    if center {
        pitched_beam(s, a, b, z - h - thick, z - thick, 3.5f64, below, (*m).trim);
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < 2 {
            {
                let mut start: V = (*t).front[i as usize];
                let mut end: V = (*t).back[i as usize];
                if dist(start, end) < 0.01f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let inward: V = mul(across, (if i != 0 { (-1i32) } else { 1 }) as f64);
                let departure: f64 = if ((*t).ramp as i32) != 0 { (z - h) } else { z };
                let arrival: f64 = departure + h;
                if !center {
                    if (is(
                        o,
                        c"stringers".as_ptr().cast_mut(),
                        c"open".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        && (*t).flight != 0
                    {
                        let x: V = add(start, inward);
                        let y: V = add(end, inward);
                        quad(
                            s,
                            xyz(x, z - thick),
                            xyz(y, z - thick),
                            xyz(y, z - thick - fmax(2.0f64, below - h)),
                            xyz(x, z - thick - below),
                            (*m).trim,
                        );
                        pitched_beam(
                            s,
                            x,
                            y,
                            z - thick - h,
                            z - thick,
                            1.5f64,
                            fmax(2.0f64, below - h),
                            (*m).trim,
                        );
                        beam(s, x, y, 1.5f64, z - h - thick, z - thick, (*m).trim);
                    } else {
                        pitched_beam(
                            s,
                            start,
                            end,
                            departure + above,
                            arrival + above,
                            1.5f64,
                            above + below,
                            (*m).trim,
                        );
                    }
                }
                if closed {
                    let inset: V = mul(inward, num(o, c"skirtInset".as_ptr().cast_mut()));
                    start = add(start, inset);
                    end = add(end, inset);
                    quad(
                        s,
                        xyz(start, (*m).base),
                        xyz(end, (*m).base),
                        xyz(end, arrival - thick),
                        xyz(start, departure - thick),
                        (*m).trim,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn deck_gate(s: *mut Scene, owner: *mut Json, mut part: DeckPart, frame: u32) {
    let mut hinge: [V; 2] = [V::default(); 2];
    let mut latch: [V; 2] = [V::default(); 2];
    let n: i32 = gate_leaves(
        &raw mut part,
        &raw mut hinge as *mut V,
        &raw mut latch as *mut V,
    );
    let style: *mut i8 = text(
        get(owner, c"deckRail".as_ptr().cast_mut()),
        c"style".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = hinge[i as usize];
                let b: V = latch[i as usize];
                let u: V = unit(sub(b, a));
                let top: f64 = part.z;
                let base: f64 = top - part.depth;
                let left: V = add(a, mul(u, 3.5f64));
                let right: V = sub(b, mul(u, 3.5f64));
                beam(s, a, left, 3.5f64, base, top, frame);
                beam(s, b, right, 3.5f64, base, top, frame);
                beam(s, left, right, 3.5f64, top - 3.5f64, top, frame);
                beam(s, left, right, 3.5f64, base, base + 3.5f64, frame);
                pitched_beam(
                    s,
                    left,
                    right,
                    base + 5.5f64,
                    top - 3.5f64,
                    3.5f64,
                    3.0f64,
                    frame,
                );
                deck_infill(
                    s,
                    owner,
                    left,
                    right,
                    base,
                    top,
                    if strcmp(style, c"glass".as_ptr().cast_mut()) == 0 {
                        c"balusters".as_ptr().cast_mut()
                    } else {
                        style
                    },
                );
                beam(
                    s,
                    sub(b, mul(u, 2.75f64)),
                    sub(b, mul(u, 1.25f64)),
                    4.25f64,
                    top - 9.0f64,
                    top - 6.0f64,
                    3420979u32,
                );
            }
            i += 1;
        }
    }
}

// A stringer has a sloping lower edge and level seats under the treads.
// Clip the body at grade so the foot rests on the landing.

unsafe fn deck_stringer(s: *mut Scene, part: DeckPart, grade: f64, wood: u32) {
    let q: [V; 4] = part.q;
    let a: V = mul(add(q[0], q[3]), 0.5f64);
    let b: V = mul(add(q[1], q[2]), 0.5f64);
    let u: V = unit(sub(b, a));
    let n: i32 = clamp(round(part.length / 11.0f64), 1.0f64, 512.0f64) as i32;
    let rise: f64 = (-part.slope) / (n as f64);
    let h: f64 = part.z - grade;
    if rise <= 0.01f64 || h <= 0.0f64 {
        return;
    }
    let len: f64 = (h * 11.0f64) / rise;
    let low: f64 = fmax(0.0f64, ((h - part.depth) * 11.0f64) / rise);
    let mid: V = add(a, mul(u, low));
    let end: V = add(a, mul(u, len));
    let depth: f64 = fmin(part.depth, h);
    pitched_beam(s, a, mid, part.z, grade + depth, 1.5f64, depth, wood);
    tapered_beam(
        s,
        mid,
        end,
        grade + depth,
        grade,
        1.5f64,
        depth,
        0.0f64,
        wood,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let top: f64 = part.z - (i as f64) * rise;
                let start: V = add(a, mul(u, (11 * i) as f64));
                tapered_beam(
                    s,
                    start,
                    add(start, mul(u, 11.0f64)),
                    top,
                    top,
                    1.5f64,
                    0.0f64,
                    rise,
                    wood,
                );
            }
            i += 1;
        }
    }
}

unsafe fn deck_model(s: *mut Scene, mut d: Deck) {
    let before: bool = (*s).section_solid;
    (*s).section_solid = true;
    let wood: u32 = surface_finish(
        s,
        d.owner,
        c"framing".as_ptr().cast_mut(),
        c"lumber-treated".as_ptr().cast_mut(),
        12031080u32,
    );
    let trim: u32 = surface_finish(
        s,
        d.owner,
        c"trim".as_ptr().cast_mut(),
        c"trim-white".as_ptr().cast_mut(),
        16052712u32,
    );
    let surface0: u32 = if !d.surface_slot.is_null() {
        surface_finish(
            s,
            d.owner,
            d.surface_slot,
            d.material,
            (if (d.slab as i32) != 0 {
                11973549
            } else {
                11964002
            }) as u32,
        )
    } else {
        trim
    };
    let concrete: u32 = if (d.slab as i32) != 0 && !d.patio {
        surface_finish(
            s,
            d.owner,
            c"slab".as_ptr().cast_mut(),
            c"concrete".as_ptr().cast_mut(),
            11315615u32,
        )
    } else {
        plan_color(
            (*s).lib,
            (*s).plan,
            c"concrete".as_ptr().cast_mut(),
            11315615u32,
        )
    };
    if (d.slab as i32) != 0 && d.n >= 3 && !(*s).framing {
        if !d.patio {
            slab(
                s,
                // SAFETY: the deck outline holds `n` live points.
                unsafe { view(d.outline, d.n) },
                d.top - 0.5f64,
                d.thickness - 0.5f64,
                null_mut::<Json>(),
                concrete,
            );
        }
        slab(
            s,
            // SAFETY: the deck outline holds `n` live points.
            unsafe { view(d.outline, d.n) },
            d.top,
            if (d.patio as i32) != 0 {
                d.thickness
            } else {
                0.5f64
            },
            null_mut::<Json>(),
            surface0,
        );
    }
    {
        // SAFETY: the deck layout holds `used` parts until it is freed below.
        let parts = unsafe { view(d.parts, d.used) };
        let mut i: usize = 0;
        'cycle1: while i < parts.len() {
            {
                let part: DeckPart = parts[i];
                let q: [V; 4] = part.q;
                let top: f64 = part.z;
                let depth: f64 = part.depth;
                if part.type_ == DK_JOINT || depth <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut rgb: u32 = wood;
                'cases2: {
                    match part.type_ {
                        DK_PLANK | DK_BORDER | DK_STEP => {
                            if (*s).framing {
                                {
                                    i += 1;
                                    continue 'cycle1;
                                }
                            }
                            rgb = surface0;
                        }
                        DK_STEP_BLOCK | DK_PAD => {
                            if (*s).framing {
                                {
                                    i += 1;
                                    continue 'cycle1;
                                }
                            }
                            rgb = concrete;
                        }
                        DK_STRINGER => {
                            deck_stringer(s, part, d.grade, wood);
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        DK_RIM => {
                            if !(*s).framing {
                                let off: V = mul(unit(sub(q[0], q[3])), 0.375f64);
                                beam(
                                    s,
                                    add(q[0], off),
                                    add(q[1], off),
                                    0.75f64,
                                    top - depth - 0.5f64,
                                    top,
                                    surface_finish(
                                        s,
                                        d.owner,
                                        c"fascia".as_ptr().cast_mut(),
                                        d.material,
                                        surface0,
                                    ),
                                );
                            }
                        }
                        DK_GATE => {
                            if !(*s).framing {
                                deck_gate(
                                    s,
                                    d.owner,
                                    part,
                                    surface_finish(
                                        s,
                                        d.owner,
                                        c"railing".as_ptr().cast_mut(),
                                        deck_rail_material(
                                            d.owner,
                                            text(
                                                get(d.owner, c"deckRail".as_ptr().cast_mut()),
                                                c"style".as_ptr().cast_mut(),
                                            ),
                                        ),
                                        trim,
                                    ),
                                );
                            }
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        DK_SKIRT => {
                            if (*s).framing {
                                {
                                    i += 1;
                                    continue 'cycle1;
                                }
                            }
                            rgb = surface_finish(
                                s,
                                d.owner,
                                c"skirt".as_ptr().cast_mut(),
                                if (d.porch as i32) != 0 {
                                    c"trim-white".as_ptr().cast_mut()
                                } else {
                                    c"lumber-treated".as_ptr().cast_mut()
                                },
                                trim,
                            );
                        }
                        DK_LINTEL => {
                            rgb = finish(s, d.owner, c"beam".as_ptr().cast_mut(), trim);
                        }
                        DK_COLUMN => {
                            rgb = finish(s, d.owner, c"posts".as_ptr().cast_mut(), trim);
                        }
                        DK_FOOT => {
                            let center: V = mul(add(q[0], q[2]), 0.5f64);
                            let ring = regular_polygon::<20>(center, 8.0f64);
                            slab(s, &ring, top, depth, null_mut::<Json>(), concrete);
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        DK_BEAM => {
                            {
                                let mut j: i32 = 0;
                                while j < d.plies {
                                    {
                                        let start: V = add(
                                            q[0],
                                            mul(
                                                sub(q[3], q[0]),
                                                ((j as f64) + 0.5f64) / (d.plies as f64),
                                            ),
                                        );
                                        beam(
                                            s,
                                            start,
                                            add(start, sub(q[1], q[0])),
                                            1.49f64,
                                            top - depth,
                                            top,
                                            wood,
                                        );
                                    }
                                    j += 1;
                                }
                            }
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        _ => {}
                    }
                }
                if fabs(part.slope) > 0.001f64 {
                    let a: V = mul(add(q[0], q[3]), 0.5f64);
                    let b: V = mul(add(q[1], q[2]), 0.5f64);
                    pitched_beam(s, a, b, top, top + part.slope, dist(q[0], q[3]), depth, rgb);
                } else {
                    block(s, q, top - depth, top, rgb, rgb);
                }
            }
            i += 1;
        }
    }
    if !(*s).framing {
        render_rails(s, &mut d.rails);
    }
    free_deck(&raw mut d);
    (*s).section_solid = before;
}

unsafe fn extras(s: *mut Scene, l: *mut Json, f: *mut Faces) {
    let p: *mut Json = (*s).plan;
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let sets: [*mut i8; 5] = [
        c"roofPlanes".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
    ];
    let layers: [*mut i8; 5] = [
        c"roof".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"plumbing".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        'cycle1: while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                if (((*s).omit_roofs as i32) != 0 && k == 0)
                    || (((*s).framing as i32) != 0 && k != 1 && k != 2)
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                (*s).section_solid = k != 3;
                let a: *mut Json = get(p, sets[k as usize]);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            let duct: bool = (strstr(
                                text(o, c"kind".as_ptr().cast_mut()),
                                c"duct".as_ptr().cast_mut(),
                            ) != (null_mut::<c_void>() as *mut i8));
                            if !object_visible(
                                p,
                                o,
                                if (duct as i32) != 0 {
                                    c"hvac".as_ptr().cast_mut()
                                } else {
                                    layers[k as usize]
                                },
                                true,
                            ) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            scene_part(
                                s,
                                o,
                                if (duct as i32) != 0 {
                                    c"hvac".as_ptr().cast_mut()
                                } else {
                                    layers[k as usize]
                                },
                            );
                            if k == 1 {
                                deck_model(s, deck_layout(p, o, null_mut::<Faces>(), -1i32));
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if k == 0 {
                                let pts: *mut Json = get(o, c"outline".as_ptr().cast_mut());
                                let q = ring_vec(PlanRef::from_raw(pts));
                                let rgb: u32 = finish(
                                    s,
                                    o,
                                    c"surface".as_ptr().cast_mut(),
                                    plan_color(
                                        (*s).lib,
                                        (*s).plan,
                                        text(o, c"material".as_ptr().cast_mut()),
                                        6510161u32,
                                    ),
                                );
                                let cuts: *mut Json = stack_roof_cuts(s, o, roof_openings(o));
                                surface(
                                    s,
                                    &q,
                                    base + num(o, c"height".as_ptr().cast_mut()),
                                    number(o, c"thickness".as_ptr().cast_mut(), 4.0f64),
                                    o,
                                    rgb,
                                    cuts,
                                );
                                drop(cuts);
                            } else if k == 2 {
                                let row = PlanRef::from_raw(o);
                                let top = base
                                    + beam_elevation(
                                        SurfaceLookup::read((*s).lib, p),
                                        PlanRef::from_raw(l),
                                        FaceView::from_raw(f),
                                        row,
                                    );
                                let wrap = row.is(c"material", c"drywall") && !(*s).framing;
                                let boards = if wrap || nominal_beam_size(row) == 0 {
                                    1
                                } else {
                                    clamp(round(row.num(c"plies")), 1., 8.) as i32
                                };
                                let normal = perp(unit(row.direction()));
                                let width = row.num(c"width") / f64::from(boards);
                                let rgb: u32 = finish(
                                    s,
                                    o,
                                    c"body".as_ptr().cast_mut(),
                                    plan_color(
                                        (*s).lib,
                                        (*s).plan,
                                        if (wrap as i32) != 0 {
                                            c"paint-ceiling".as_ptr().cast_mut()
                                        } else {
                                            c"lumber-spf".as_ptr().cast_mut()
                                        },
                                        (if (wrap as i32) != 0 {
                                            16776437
                                        } else {
                                            13939330
                                        }) as u32,
                                    ),
                                );
                                {
                                    let mut k0: i32 = 0;
                                    while k0 < boards {
                                        {
                                            let shift: V = mul(
                                                normal,
                                                width
                                                    * (((k0 as f64) + 0.5f64)
                                                        - (boards as f64) * 0.5f64),
                                            );
                                            beam(
                                                s,
                                                add(pt(o, c"a".as_ptr().cast_mut()), shift),
                                                add(pt(o, c"b".as_ptr().cast_mut()), shift),
                                                width,
                                                top - num(o, c"depth".as_ptr().cast_mut()),
                                                top,
                                                rgb,
                                            );
                                        }
                                        k0 += 1;
                                    }
                                }
                            } else if k == 3 {
                                run_model(s, o, (*s).xray);
                            } else {
                                let mut model0: StairModel = StairModel {
                                    s: s,
                                    o: o,
                                    wood: finish(
                                        s,
                                        o,
                                        c"tread".as_ptr().cast_mut(),
                                        finish(
                                            s,
                                            o,
                                            c"treads".as_ptr().cast_mut(),
                                            (if (is(
                                                o,
                                                c"type".as_ptr().cast_mut(),
                                                c"ramp".as_ptr().cast_mut(),
                                            )
                                                as i32)
                                                != 0
                                            {
                                                11381413
                                            } else {
                                                12093530
                                            }) as u32,
                                        ),
                                    ),
                                    side: finish(
                                        s,
                                        o,
                                        c"riser".as_ptr().cast_mut(),
                                        finish(s, o, c"risers".as_ptr().cast_mut(), 16117732u32),
                                    ),
                                    trim: finish(
                                        s,
                                        o,
                                        c"stringer".as_ptr().cast_mut(),
                                        16118763u32,
                                    ),
                                    carpet: finish(
                                        s,
                                        o,
                                        c"runner".as_ptr().cast_mut(),
                                        10065292u32,
                                    ),
                                    base: base,
                                };
                                let stairs: StairLayout = stair_layout(
                                    p,
                                    o,
                                    Some(stair_piece),
                                    &raw mut model0 as *mut c_void,
                                );
                                let mut rails: RailList = RailList::default();
                                stair_rails(p, o, &raw mut rails);
                                render_rails(s, &mut rails);
                                if is(
                                    o,
                                    c"type".as_ptr().cast_mut(),
                                    c"spiral".as_ptr().cast_mut(),
                                ) {
                                    let radius =
                                        number(o, c"innerRadius".as_ptr().cast_mut(), 2.25f64);
                                    let q = regular_polygon::<24>(xy(o), radius);
                                    slab(
                                        s,
                                        &q,
                                        stairs.base + stairs.rise,
                                        stairs.rise,
                                        null_mut::<Json>(),
                                        6908262u32,
                                    );
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    (*s).section_solid = false;
}

/// Least and greatest extent of a ring along `axis`, or zeros when empty.
pub(crate) fn axis_span(ring: &[V], axis: V) -> (f64, f64) {
    let Some((&first, rest)) = ring.split_first() else {
        return (0.0, 0.0);
    };
    let start = dot(first, axis);
    rest.iter().fold((start, start), |(lo, hi), &p| {
        let a = dot(p, axis);
        (fmin(lo, a), fmax(hi, a))
    })
}

/// Direction of the longest side of a ring. Near ties keep the first side.
fn longest_side(ring: &[V]) -> V {
    let mut axis = v(1.0, 0.0);
    let mut longest = 0.0;
    for (i, &p) in ring.iter().enumerate() {
        let e = sub(ring[(i + 1) % ring.len()], p);
        if length(e) > longest + 1e-06 {
            axis = unit(e);
            longest = length(e);
        }
    }
    axis
}

#[no_mangle]
pub unsafe extern "C" fn span_axis(room: *mut Room, axis: V, lo: *mut f64, hi: *mut f64) {
    (*lo, *hi) = axis_span(room_ring(room), axis);
}

pub(crate) fn ceiling_axis(corners: &[V], spec: PlanRef<'_>) -> V {
    let mut axis = longest_side(corners);
    if fabs(axis.x) < fabs(axis.y) - 1e-9 {
        axis = perp(axis);
    }
    let size = ring_dimensions(corners);
    if spec.is(c"direction", c"y") || (!spec.is(c"direction", c"x") && size.y > size.x + 1e-6) {
        axis = perp(axis);
    }
    axis = perp(axis);
    if axis.x + axis.y < 0. {
        mul(axis, -1.)
    } else {
        axis
    }
}

fn slope_axis<'a>(
    corners: &[V],
    spec: PlanRef<'_>,
    vault: bool,
    boundary: impl Iterator<Item = &'a Stretch>,
    thickness: impl Fn(*mut Json) -> f64,
) -> V {
    let axis = ceiling_axis(corners, spec);
    if !vault {
        return axis;
    }
    let (lo, hi) = axis_span(corners, axis);
    let (mut low, mut high) = (0., 0.);
    for edge in boundary {
        if edge.left >= 0 && edge.right >= 0 {
            continue;
        }
        let a = dot(edge.a, axis);
        let b = dot(edge.b, axis);
        let tolerance = thickness(edge.wall) * 0.5 + 2.;
        if fabs(a - lo) <= tolerance && fabs(b - lo) <= tolerance {
            low += dist(edge.a, edge.b);
        }
        if fabs(a - hi) <= tolerance && fabs(b - hi) <= tolerance {
            high += dist(edge.a, edge.b);
        }
    }
    if (high > low + 0.01) != spec.flag(c"flip") {
        mul(axis, -1.)
    } else {
        axis
    }
}

/// Share the plan's ceiling direction and edge thickness rules with 3D.
pub(crate) fn room_slope_axis(
    plan: PlanRef<'_>,
    faces: FaceView<'_>,
    index: i32,
    spec: PlanRef<'_>,
    vaulted: bool,
) -> V {
    let walls = plan.field(c"walls");
    slope_axis(
        faces.corners(index),
        spec,
        vaulted,
        faces.boundary(index),
        |id| walls.resolve_child(id).num(c"thickness"),
    )
}

/// # Safety
/// The room comes from the live graph. Its corner and edge arrays
/// and the referenced walls remain readable for this calculation.
#[no_mangle]
pub unsafe extern "C" fn rise_axis(r: *mut Room, c: *mut Json, f: *mut Faces, vault: bool) -> V {
    let Some(room) = (unsafe { r.as_ref() }) else {
        return v(0., 1.);
    };
    let faces = unsafe { FaceView::from_raw(f) };
    let corners = unsafe { room_corners(room) };
    let sides = unsafe { view(room.edges, room.n) };
    let boundary = sides
        .iter()
        .filter_map(|&k| faces.edges().get(usize::try_from(k).ok()? / 2));
    slope_axis(
        corners,
        unsafe { PlanRef::from_raw(c) },
        vault,
        boundary,
        |wall| unsafe { PlanRef::from_raw(wall) }.num(c"thickness"),
    )
}

/* Local vertical coordinates are measured from the level datum. A room can
raise or lower its finished floor independently of adjacent rooms. */

pub(crate) fn room_base_offset(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    tag: PlanRef<'_>,
) -> f64 {
    if let Some(kind) = room_platform_kind(lib, plan, tag) {
        return deck_elevation(tag, kind);
    }
    let mut z = floor_adjustment(tag);
    let foundation = plan.field(c"foundation");
    if level.same_node(first_site_floor(plan))
        && foundation.flag(c"built")
        && RoomProfiles::new(PlanRef::empty(), lib, plan).kind(tag) == c"garage"
    {
        z -= foundation.number(c"garageDrop", 4.);
    }
    z
}

/// # Safety
/// This drawing, its scene library and the supplied room buffers and tags
/// remain readable while the containing room is located.
#[no_mangle]
pub unsafe extern "C" fn room_offset(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    pos: V,
) -> f64 {
    // SAFETY: room_at and face_rooms borrow the same unchanged buffers.
    let Some(room) = unsafe { face_rooms(faces) }.get(unsafe { room_at(faces, pos) } as usize)
    else {
        return 0.;
    };
    unsafe {
        room_base_offset(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(level),
            PlanRef::from_raw(room.tag),
        )
    }
}

/// The ceiling plane includes a foot of overlap for the adjoining walls.
fn ceiling_reach(plane: PlanRef<'_>) -> ([V; 4], [V; 4]) {
    let q = plane_outline(plane);
    let mut grown = [V::default(); 4];
    if !offset_outline(&q, -12., &mut grown) {
        grown = q;
    }
    (q, grown)
}

#[derive(Clone, Copy)]
pub(crate) struct RoomHeights {
    pub(crate) floor: f64,
    pub(crate) ceiling: f64,
}

impl RoomHeights {
    pub(crate) fn clearance(self) -> f64 {
        self.ceiling - self.floor
    }
}

fn upper_limit(lookup: SurfaceLookup<'_>, level: PlanRef<'_>, pos: V) -> f64 {
    let plan = lookup.plan;
    let levels = plan.field(c"levels");
    let Some(index) = levels.child_index(level.as_ptr().cast_mut()) else {
        return f64::INFINITY;
    };
    let above = levels.at(index + 1);
    if above.is_null() {
        return f64::INFINITY;
    }
    let upper = DetectedFaces::new(plan, above.id());
    let Some(room) = upper.room_at(pos).and_then(|i| upper.rooms().get(i)) else {
        return f64::INFINITY;
    };
    let tag = plan.field(c"roomTags").resolve_child(room.tag);
    let functions = if lookup.library.is_null() {
        lookup.loaded
    } else {
        lookup.library
    };
    if RoomProfiles::new(lookup.library, functions, plan).kind(tag) == c"open-below" {
        return f64::INFINITY;
    }
    above.num(c"elevation") - level.num(c"elevation") - above.num(c"floorThickness")
        + floor_adjustment(tag)
}

fn roof_limit(plan: PlanRef<'_>, level: PlanRef<'_>, pos: V, follow: bool) -> f64 {
    let mut roof = f64::INFINITY;
    for plane in plan.field(c"roofPlanes").children() {
        if plane.is(c"levelId", level.id())
            && !plane.has(c"dormerId")
            && !plane.has(c"returnOf")
            && inside_ring(plane.field(c"outline"), pos)
        {
            roof = fmin(
                roof,
                roof_elevation(plane, pos) - plane.num(c"thickness") - level.num(c"elevation"),
            );
        }
    }
    if follow {
        for plane in plan
            .field(c"ceilingPlanes")
            .children()
            .filter(|o| o.is(c"levelId", level.id()))
        {
            let (q, grown) = ceiling_reach(plane);
            if contains(&grown, pos) {
                let rise =
                    dot(sub(pos, q[0]), unit(plane.point(c"up"))) * plane.num(c"pitch") / 12.;
                roof = fmin(roof, plane.num(c"height") + rise);
            }
        }
    }
    roof
}

pub(crate) fn room_heights(
    lookup: SurfaceLookup<'_>,
    level: PlanRef<'_>,
    faces: FaceView<'_>,
    pos: V,
) -> RoomHeights {
    let plan = lookup.plan;
    let i = faces.room_at(pos);
    let Some(room) = faces.room(i) else {
        return RoomHeights {
            floor: 0.,
            ceiling: level.number(c"height", 96.),
        };
    };
    let tag = plan.field(c"roomTags").resolve_child(room.tag);
    let floor = room_base_offset(lookup.loaded, plan, level, tag);
    let spec = tag.field(c"ceiling");
    let cathedral = spec.is(c"type", c"cathedral");
    let vault = spec.is(c"type", c"vaulted");
    let mut z = ceiling_for_room(plan, faces, i, level.num(c"height"));
    let cap = upper_limit(lookup, level, pos);
    if cathedral || vault {
        let follow = cathedral && spec.option(c"followRoof", true);
        let roof = roof_limit(plan, level, pos, follow);
        if follow && roof.is_finite() {
            z = roof;
        } else {
            let corners = faces.corners(i);
            let axis = room_slope_axis(plan, faces, i, spec, vault);
            let (lo, hi) = axis_span(corners, axis);
            let x = dot(pos, axis);
            let run = if cathedral {
                fmin(x - lo, hi - x)
            } else {
                x - lo
            };
            z += run * clamp(spec.number(c"pitch", 6.), 0., 120.) / 12.;
        }
        z = fmin(z, roof);
    }
    let ceiling = fmin(z, cap) - fmax(0., spec.number(c"finish", 0.5) - 0.5);
    RoomHeights { floor, ceiling }
}

/// # Safety
/// The plan, library, level and detected graph are readable. A non-null
/// floor points to writable storage for a single height.
#[no_mangle]
pub unsafe extern "C" fn ceiling_at(
    lib: Library,
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    pos: V,
    floor: *mut f64,
) -> f64 {
    let heights = room_heights(
        unsafe { SurfaceLookup::read(lib, p) },
        unsafe { PlanRef::from_raw(level) },
        unsafe { FaceView::from_raw(faces) },
        pos,
    );
    if !floor.is_null() {
        unsafe { floor.write(heights.floor) };
    }
    heights.ceiling
}

/// Copies a ring into a new JSON array that the caller owns.
unsafe fn ring_points(q: &[V]) -> *mut Json {
    let ring: *mut Json = node(ARRAY);
    for &p in q {
        push(ring, point(p));
    }
    ring
}

#[no_mangle]
pub unsafe extern "C" fn overlaps_room(room: *mut Room, q: *mut V, n: i32) -> bool {
    // SAFETY: the caller supplies a live room and `n` outline points.
    unsafe { rings_overlap((*room).label, room_ring(room), view(q, n)) }
}

/// Whether outline `q` covers any part of `ring`. `label` is a point inside
/// the ring, so an outline around the whole ring counts too.
pub(crate) fn rings_overlap(label: V, ring: &[V], q: &[V]) -> bool {
    if !(3..=2048).contains(&q.len()) {
        return false;
    }
    if contains(q, label)
        || q.iter().any(|&p| contains(ring, p))
        || ring.iter().any(|&p| contains(q, p))
    {
        return true;
    }
    ring.iter().enumerate().any(|(i, &a)| {
        let u = sub(ring[(i + 1) % ring.len()], a);
        q.iter().enumerate().any(|(j, &b)| {
            let w = sub(q[(j + 1) % q.len()], b);
            let det = cross(u, w);
            if fabs(det) < 1e-09 {
                return false;
            }
            let t = cross(sub(b, a), w) / det;
            let r = cross(sub(b, a), u) / det;
            t > 0.0 && t < 1.0 && r > 0.0 && r < 1.0
        })
    })
}

/// Adds one height plane, limited to `ring` when there is one. Takes
/// ownership of `ring`.
///
/// # Safety
/// `zones` must be a live JSON array and `ring` null or an owned one.
unsafe fn add_zone(
    e: &mut Envelope<'_>,
    zones: *mut Json,
    ring: *mut Json,
    height: f64,
    gradient: V,
) {
    if e.full() {
        drop(ring);
        return;
    }
    if !ring.is_null() {
        push(zones, ring);
    }
    e.planes.push(HeightPlane {
        slope: gradient,
        offset: height,
        zone: if !ring.is_null() { count(zones) } else { 0 },
    });
}

unsafe fn coffer_beams(
    s: *mut Scene,
    room: *mut Room,
    c: *mut Json,
    outline: &[V],
    z: f64,
    width: f64,
    depth: f64,
    rgb: u32,
    holes: *mut Json,
) -> f64 {
    let cap = usize::try_from((*room).n * 2 + 8).unwrap_or(8);
    let mut a: Vec<V> = vec![V::default(); cap];
    let mut b: Vec<V> = vec![V::default(); cap];
    let mut axis: V = ceiling_axis(room_ring(room), PlanRef::from_raw(c));
    let mut grid: f64 = 0.0f64;
    let spacing: f64 = clamp(
        number(c, c"cofferSpacing".as_ptr().cast_mut(), 48.0f64),
        4.0f64,
        1200.0f64,
    );
    let cuts: *mut Json = if !holes.is_null() {
        copy(holes)
    } else {
        node(ARRAY)
    };
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let (lo, hi) = axis_span(room_ring(room), axis);
                let divisions: i32 = clamp(round((hi - lo) / spacing), 1.0f64, 40.0f64) as i32;
                {
                    let mut j: i32 = 1;
                    while j < divisions {
                        {
                            let x: f64 = lo + ((hi - lo) * (j as f64)) / (divisions as f64);
                            let mut n = clip_into(outline, axis, x - width / 2.0f64, &mut a);
                            n = clip_into(
                                &a[..n],
                                mul(axis, -1i32 as f64),
                                (-x) - width / 2.0f64,
                                &mut b,
                            );
                            if n >= 3 {
                                if !s.is_null() {
                                    surface(
                                        s,
                                        &b[..n],
                                        z,
                                        depth,
                                        null_mut::<Json>(),
                                        rgb,
                                        if k != 0 { cuts } else { holes },
                                    );
                                } else {
                                    grid += fmax(
                                        0.0f64,
                                        SheetProfile::new(&b[..n])
                                            .openings(PlanRef::from_raw(holes).children())
                                            .sweep(None, &mut |_| {}),
                                    ) / width;
                                }
                                if k == 0 && n < 256 {
                                    push(cuts, ring_points(&b[..n]));
                                }
                            }
                        }
                        j += 1;
                    }
                }
                axis = perp(axis);
            }
            k += 1;
        }
    }
    drop(cuts);
    return grid;
}

unsafe fn detailed_ceiling(
    s: *mut Scene,
    room: *mut Room,
    c: *mut Json,
    z: f64,
    thick: f64,
    under: bool,
    rgb: u32,
    holes: *mut Json,
    measure: Option<&mut RoomMeasure>,
) {
    let tray: bool = is(c, c"type".as_ptr().cast_mut(), c"tray".as_ptr().cast_mut());
    let width: f64 = clamp(
        number(
            c,
            if (tray as i32) != 0 {
                c"trayInset".as_ptr().cast_mut()
            } else {
                c"beamWidth".as_ptr().cast_mut()
            },
            (if (tray as i32) != 0 { 18 } else { 6 }) as f64,
        ),
        0.1f64,
        1200.0f64,
    );
    let rise: f64 = clamp(
        number(
            c,
            if (tray as i32) != 0 {
                c"trayRise".as_ptr().cast_mut()
            } else {
                c"beamDepth".as_ptr().cast_mut()
            },
            (if (tray as i32) != 0 { 12 } else { 6 }) as f64,
        ),
        0.1f64,
        1200.0f64,
    );
    let top: f64 = z
        + (if (tray as i32) != 0
            && (option(c, c"trayRecess".as_ptr().cast_mut(), true) as i32) != 0
            && !under
        {
            rise
        } else {
            0.0f64
        });
    let lower: f64 = top - rise;
    let ring = room_ring(room);
    let n = ring.len();
    let mut band: Vec<V> = vec![V::default(); n];
    let mut center: Vec<V> = band.clone();
    if let Some(measure) = measure {
        if measure.ceiling > 0.0f64 && offset_outline(ring, width, &mut band) {
            let mut perimeter: f64 = 0.0f64;
            for (k, &p) in band.iter().enumerate() {
                perimeter += dist(p, band[(k + 1) % n]);
            }
            if tray {
                if (is(
                    c,
                    c"traySides".as_ptr().cast_mut(),
                    c"sloped".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && offset_outline(ring, width + rise, &mut center)
                {
                    let band_area: f64 = fabs(outline_area(&band)) - fabs(outline_area(&center));
                    measure.board += fmax(0.0f64, band_area) * (sqrt(2.0f64) - 1.0f64);
                } else {
                    measure.board += perimeter * rise;
                    if flag(c, c"trayCrown".as_ptr().cast_mut()) {
                        measure.crown = perimeter;
                    }
                }
            } else {
                let grid: f64 = coffer_beams(
                    null_mut::<Scene>(),
                    room,
                    c,
                    &band,
                    top,
                    width,
                    rise,
                    rgb,
                    holes,
                );
                measure.board += rise * (perimeter + 2.0f64 * grid);
                measure.beams = grid + perimeter;
            }
        }
    } else if !offset_outline(ring, width, &mut band) {
        surface(s, ring, z + thick, thick, null_mut::<Json>(), rgb, holes);
    } else {
        if !tray
            || !is(
                c,
                c"traySides".as_ptr().cast_mut(),
                c"sloped".as_ptr().cast_mut(),
            )
            || !offset_outline(ring, width + rise, &mut center)
        {
            center.copy_from_slice(&band);
        }
        let cut: *mut Json = if !holes.is_null() {
            copy(holes)
        } else {
            node(ARRAY)
        };
        push(cut, ring_points(&band));
        surface(
            s,
            ring,
            if (tray as i32) != 0 {
                (lower + thick)
            } else {
                top
            },
            if (tray as i32) != 0 { thick } else { rise },
            null_mut::<Json>(),
            rgb,
            cut,
        );
        drop(cut);
        if tray {
            for i in 0..n {
                let j = (i + 1) % n;
                quad(
                    s,
                    xyz(band[i], lower),
                    xyz(band[j], lower),
                    xyz(center[j], top),
                    xyz(center[i], top),
                    rgb,
                );
                if flag(c, c"trayCrown".as_ptr().cast_mut()) {
                    beam(s, center[i], center[j], 2.0f64, top - 3.0f64, top, rgb);
                }
            }
        }
        surface(
            s,
            &center,
            top + thick,
            thick,
            null_mut::<Json>(),
            rgb,
            holes,
        );
        if !tray {
            coffer_beams(s, room, c, &band, top, width, rise, rgb, holes);
        }
    }
}

unsafe fn ceiling_model(
    s: *mut Scene,
    l: *mut Json,
    faces: *mut Faces,
    index: i32,
    upper: &[Room],
    next: *mut Json,
    holes: *mut Json,
    rises: Option<&mut Vec<Rise>>,
    emit: bool,
    mut measure: Option<&mut RoomMeasure>,
) {
    let Some(found) = face_rooms(faces).get(index as usize) else {
        return;
    };
    let room: *mut Room = (&raw const *found).cast_mut();
    let ring: &[V] = room_ring(room);
    let tag: *mut Json = (*room).tag;
    let c: *mut Json = get(tag, c"ceiling".as_ptr().cast_mut());
    let p: *mut Json = (*s).plan;
    let kind: *mut i8 = room_kind((*s).lib, p, tag);
    if ((is(c, c"type".as_ptr().cast_mut(), c"none".as_ptr().cast_mut()) as i32) != 0
        || strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"attic".as_ptr().cast_mut()) == 0
        || (*room).n < 3)
    {
        return;
    }
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let z: f64 = base + ceiling_base(faces, index, num(l, c"height".as_ptr().cast_mut()));
    let thickness: f64 = clamp(
        number(c, c"finish".as_ptr().cast_mut(), 0.5f64),
        0.01f64,
        120.0f64,
    );
    if let Some(measure) = measure.as_deref_mut() {
        let area = SheetProfile::new(ring)
            .openings(PlanRef::from_raw(holes).children())
            .sweep(None, &mut |_| {});
        measure.ceiling = if area < 0.0f64 { (*room).area } else { area };
        measure.board = measure.ceiling;
    }
    let rgb: u32 = if measure.is_some() {
        0u32
    } else {
        finish(s, tag, c"ceiling".as_ptr().cast_mut(), 16776437u32)
    };
    let mut e: Envelope = Envelope {
        holes: count(holes),
        low: z,
        rises: (if (is(
            c,
            c"type".as_ptr().cast_mut(),
            c"cathedral".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                c,
                c"type".as_ptr().cast_mut(),
                c"vaulted".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            rises
        } else {
            None
        }),
        ring,
        sides: view((*room).edges, (*room).n),
        edges: face_edges(faces),
        level: base,
        emit: emit,
        // Set right before the sweep, the only part that reports facets.
        measure: None,
        planes: Vec::new(),
    };
    let zones: *mut Json = if !holes.is_null() {
        copy(holes)
    } else {
        node(ARRAY)
    };
    let underside: f64 = num(next, c"elevation".as_ptr().cast_mut())
        - num(next, c"floorThickness".as_ptr().cast_mut());
    for r in upper {
        if e.full() {
            break;
        }
        {
            {
                if strcmp(
                    room_kind((*s).lib, p, r.tag),
                    c"open-below".as_ptr().cast_mut(),
                ) == 0
                    || !rings_overlap((*room).label, ring, room_ring(r))
                {
                    continue;
                }
                let h: f64 = underside + room_floor_offset(r.tag);
                add_zone(
                    &mut e,
                    zones,
                    ring_points(room_ring(r)),
                    h,
                    v(0.0f64, 0.0f64),
                );
                e.low = fmin(e.low, h);
            }
        }
    }
    let caps = e.planes.len();
    if (emit as i32) != 0
        && !(*s).cut_only.is_null()
        && !is(
            c,
            c"type".as_ptr().cast_mut(),
            c"cathedral".as_ptr().cast_mut(),
        )
        && !is(
            c,
            c"type".as_ptr().cast_mut(),
            c"vaulted".as_ptr().cast_mut(),
        )
    {
        let saved = (*s).triangle;
        (*s).triangle = (*s).cut_only;
        surface(s, ring, e.low, thickness, null_mut::<Json>(), rgb, holes);
        let joist: f64 =
            FramingStock::joist(PlanRef::from_raw(p), PlanRef::from_raw(l), true).depth();
        if joist > thickness {
            surface(
                s,
                ring,
                z + joist,
                joist - thickness,
                null_mut::<Json>(),
                rgb,
                zones,
            );
        }
        (*s).triangle = saved;
    }
    if let Some(measure) = measure.as_deref_mut() {
        measure.peak = e.low - base;
    }
    if (is(c, c"type".as_ptr().cast_mut(), c"tray".as_ptr().cast_mut()) as i32) != 0
        || (is(
            c,
            c"type".as_ptr().cast_mut(),
            c"coffered".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        if let Some(measure) = measure.as_deref_mut() {
            if is(c, c"type".as_ptr().cast_mut(), c"tray".as_ptr().cast_mut())
                && option(c, c"trayRecess".as_ptr().cast_mut(), true)
                && caps == 0
            {
                measure.peak += number(c, c"trayRise".as_ptr().cast_mut(), 12.0f64);
            }
        }
        detailed_ceiling(s, room, c, e.low, thickness, caps > 0, rgb, holes, measure);
        drop(zones);
        return;
    }
    let cathedral: bool = is(
        c,
        c"type".as_ptr().cast_mut(),
        c"cathedral".as_ptr().cast_mut(),
    );
    let vault: bool = is(
        c,
        c"type".as_ptr().cast_mut(),
        c"vaulted".as_ptr().cast_mut(),
    );
    if !cathedral && !vault && e.low >= z - 0.001f64 {
        if emit {
            surface(
                s,
                ring,
                z + thickness,
                thickness,
                null_mut::<Json>(),
                rgb,
                holes,
            );
        }
        drop(zones);
        return;
    }
    if (cathedral as i32) != 0 || (vault as i32) != 0 {
        let roofs: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(roofs) {
                {
                    let r: *mut Json = at(roofs, i);
                    let outline0: *mut Json = get(r, c"outline".as_ptr().cast_mut());
                    let n: i32 = count(outline0);
                    if !is(r, c"levelId".as_ptr().cast_mut(), id(l))
                        || n < 3
                        || n > 2048
                        || get(r, c"baseA".as_ptr().cast_mut()).is_null()
                        || get(r, c"up".as_ptr().cast_mut()).is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let q = ring_vec(PlanRef::from_raw(outline0));
                    if rings_overlap((*room).label, ring, &q) {
                        add_zone(
                            &mut e,
                            zones,
                            copy(outline0),
                            roof_z(r, v(0.0f64, 0.0f64)) - num(r, c"thickness".as_ptr().cast_mut()),
                            mul(
                                pt(r, c"up".as_ptr().cast_mut()),
                                num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64,
                            ),
                        );
                    }
                    if e.full() {
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
        let follow: bool = (cathedral as i32) != 0
            && (option(c, c"followRoof".as_ptr().cast_mut(), true) as i32) != 0;
        if follow {
            let planes: *mut Json = get(p, c"ceilingPlanes".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                'cycle4: while i < count(planes) {
                    {
                        let o: *mut Json = at(planes, i);
                        if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                            {
                                i += 1;
                                continue 'cycle4;
                            }
                        }
                        let (q, grown) = ceiling_reach(PlanRef::from_raw(o));
                        if !rings_overlap((*room).label, ring, &q) {
                            {
                                i += 1;
                                continue 'cycle4;
                            }
                        }
                        let g: V = mul(
                            unit(pt(o, c"up".as_ptr().cast_mut())),
                            num(o, c"pitch".as_ptr().cast_mut()) / 12.0f64,
                        );
                        add_zone(
                            &mut e,
                            zones,
                            ring_points(&grown),
                            (base + num(o, c"height".as_ptr().cast_mut())) - dot(g, q[0]),
                            g,
                        );
                        if e.full() {
                            break 'cycle4;
                        }
                    }
                    i += 1;
                }
            }
        }
        if !follow || e.planes.len() == caps {
            let axis: V = rise_axis(room, c, faces, vault);
            let (start, end) = axis_span(ring, axis);
            let pitch: f64 = clamp(
                number(c, c"pitch".as_ptr().cast_mut(), 6.0f64),
                0.0f64,
                120.0f64,
            ) / 12.0f64;
            e.planes.push(HeightPlane {
                slope: mul(axis, pitch),
                offset: z - pitch * start,
                zone: 0,
            });
            if cathedral {
                e.planes.push(HeightPlane {
                    slope: mul(axis, -pitch),
                    offset: z + pitch * end,
                    zone: 0,
                });
            }
        }
    } else {
        add_zone(&mut e, zones, null_mut::<Json>(), z, v(0.0f64, 0.0f64));
    }
    if let Some(measure) = measure.as_deref_mut() {
        measure.board = 0.0f64;
    }
    let low: f64 = e.low;
    e.measure = measure.as_deref_mut();
    let profile = SheetProfile::new(ring).openings(PlanRef::from_raw(zones).children());
    if sweep_sheet(s, &profile, z, thickness, null_mut(), rgb, Some(&mut e)) < 0. {
        if emit {
            surface(
                s,
                ring,
                low + thickness,
                thickness,
                null_mut::<Json>(),
                rgb,
                holes,
            );
        }
        if let Some(measure) = measure {
            measure.board = measure.ceiling;
        }
    }
    drop(zones);
}

#[no_mangle]
pub unsafe extern "C" fn ceiling_peak(
    lib: Library,
    p: *mut Json,
    level: i32,
    rooms: *mut Faces,
    index: i32,
) -> f64 {
    let l: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), level);
    let next: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), level + 1);
    if l.is_null() || index < 0 || index >= (*rooms).n {
        return 0.0f64;
    }
    let mut s: Scene = Scene {
        lib: lib,
        plan: p,
        level: l,
        faces: rooms,
        room: index,
        ..Default::default()
    };
    let upper = (!next.is_null())
        .then(|| DetectedFaces::new(PlanRef::from_raw(p), PlanRef::from_raw(next).id()));
    let upper_rooms = upper.as_ref().map_or(&[][..], |found| found.rooms());
    let mut m: RoomMeasure = RoomMeasure::default();
    ceiling_model(
        &raw mut s,
        l,
        rooms,
        index,
        upper_rooms,
        next,
        null_mut::<Json>(),
        None,
        false,
        Some(&mut m),
    );
    return m.peak;
}

/// # Safety
/// The library, plan and detected rooms must be readable for this call.
/// The caller releases the returned array with free.
#[no_mangle]
pub unsafe extern "C" fn measure_rooms(
    lib: Library,
    p: *mut Json,
    index: i32,
    rooms: *mut Faces,
) -> *mut RoomMeasure {
    // SAFETY: forward the same live native inputs, and copy only for C.
    crt_copy(&unsafe { room_measures(lib, PlanRef::from_raw(p), index, rooms) })
}

/// # Safety
/// The library and complete graph belong to this drawing. Both levels
/// and their linked plan nodes stay readable during the ceiling calculation.
pub(crate) unsafe fn room_measures(
    lib: Library,
    plan: PlanRef<'_>,
    index: i32,
    rooms: *mut Faces,
) -> Vec<RoomMeasure> {
    // SAFETY: the graph and both libraries are borrowed for this call.
    let (graph, catalog, loaded) = unsafe {
        (
            FaceView::from_raw(rooms),
            PlanRef::from_raw(lib.data),
            PlanRef::from_raw(scene_library().data),
        )
    };
    if graph.rooms().is_empty() {
        return Vec::new();
    }
    let levels = plan.field(c"levels");
    let level = levels.at(index);
    let next = levels.at(index.saturating_add(1));
    let mut scene = Scene {
        lib,
        plan: plan.as_ptr().cast_mut(),
        level: level.as_ptr().cast_mut(),
        faces: rooms,
        ..Default::default()
    };
    let upper = (!next.is_null()).then(|| DetectedFaces::new(plan, next.id()));
    let upper_rooms = upper.as_ref().map_or(&[][..], |found| found.rooms());
    let cuts = |floor| floor_stair_cuts(plan, floor, None);
    let mut below = cuts(index);
    let mut above = cuts(index.saturating_add(1));
    let stacks = drawing_chimneys(catalog, loaded, plan);
    let (low, high) = chimneys::floor_cuts(plan, level, &stacks);
    for (slot, extra) in [(&mut below, low), (&mut above, high)] {
        if let Some(extra) = extra {
            slot.get_or_insert_with(json::Owned::empty_array)
                .edit()
                .append_rows(extra);
        }
    }
    if let Some(upper) = upper.as_ref() {
        let profiles = RoomProfiles::new(
            catalog,
            if catalog.is_null() { loaded } else { catalog },
            plan,
        );
        for (i, room) in upper.rooms().iter().enumerate() {
            if profiles.kind(plan.field(c"roomTags").resolve_child(room.tag)) == c"open-below" {
                above
                    .get_or_insert_with(json::Owned::empty_array)
                    .edit()
                    .append_owned(owned_ring(upper.corners(i).iter().copied()));
            }
        }
    }
    let holes = below.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    let overhead = above.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    let mut measures = vec![RoomMeasure::default(); graph.rooms().len()];
    for (i, (room, measure)) in graph.rooms().iter().zip(&mut measures).enumerate() {
        let points = graph.corners(i as i32);
        if points.len() < 3 {
            continue;
        }
        let a = SheetProfile::new(points)
            .openings(holes.children())
            .sweep(None, &mut |_| {});
        measure.floor = if a >= 0. { a } else { room.area };
        scene.room = i as i32;
        // SAFETY: both room lists and owned cuts stay live through this
        // non-emitting call. Only the current measurement is writable.
        unsafe {
            ceiling_model(
                &raw mut scene,
                level.as_ptr().cast_mut(),
                rooms,
                i as i32,
                upper_rooms,
                next.as_ptr().cast_mut(),
                overhead.as_ptr().cast_mut(),
                None,
                false,
                Some(measure),
            )
        };
    }
    measures
}

/// Sorted wall profiles own their storage. The wall addresses in Rise
/// serve as identifiers only. No interior pointers survive a reallocation.
#[derive(Default)]
pub(crate) struct WallRises(Vec<Rise>);

impl WallRises {
    pub(crate) fn for_wall(&self, wall: PlanRef<'_>) -> &[Rise] {
        &self.0[wall_run(&self.0, wall.as_ptr().cast_mut())]
    }

    /// # Safety
    /// The library and detection graph must be readable, including links
    /// from detected rooms back into this level of the drawing.
    pub(crate) unsafe fn build(lib: Library, plan: PlanRef<'_>, index: i32, f: *mut Faces) -> Self {
        let mut values = Vec::new();
        let p = plan.as_ptr().cast_mut();
        let mut scene = Scene {
            lib,
            plan: p,
            ..Scene::default()
        };
        let levels = plan.field(c"levels");
        let level = levels.at(index);
        let next = levels.at(index.saturating_add(1));
        let mut upper = None;
        let rooms = unsafe { face_rooms(f) };
        for (i, room) in rooms.iter().enumerate() {
            let tag = unsafe { PlanRef::from_raw(room.tag) };
            if !matches!(
                tag.field(c"ceiling").text(c"type").to_bytes(),
                b"cathedral" | b"vaulted"
            ) {
                continue;
            }
            if upper.is_none() && !next.is_null() {
                upper = Some(DetectedFaces::new(plan, next.id()));
            }
            // SAFETY: the two floors and all room slices live for this
            // synchronous calculation. Scene receives only the rise buffer.
            unsafe {
                ceiling_model(
                    &raw mut scene,
                    level.as_ptr().cast_mut(),
                    f,
                    i as i32,
                    upper.as_ref().map_or(&[][..], |found| found.rooms()),
                    next.as_ptr().cast_mut(),
                    null_mut(),
                    Some(&mut values),
                    false,
                    None,
                )
            };
        }
        unsafe { roof_profiles(p, index, f, &mut values) };
        values.sort_by(rise_order);
        Self(values)
    }
}

/// # Safety
/// The plan, library and detected rooms must remain readable for the call.
/// The returned array has C ownership and is released with free.
#[no_mangle]
pub unsafe extern "C" fn build_wall_profiles(
    lib: Library,
    p: *mut Json,
    index: i32,
    f: *mut Faces,
) -> Profiles {
    let WallRises(values) = unsafe { WallRises::build(lib, PlanRef::from_raw(p), index, f) };
    // Keep the growth steps of the old list: 64 items, then doubling.
    let capacity = if values.is_empty() {
        0
    } else {
        values.len().next_power_of_two().max(64)
    };
    Profiles {
        items: crt_copy_with_capacity(&values, capacity),
        n: values.len() as i32,
        capacity: capacity as i32,
    }
}

fn slab_model(out: &mut SceneOutput<'_>, slab: PlanRef<'_>, base: f64, added_cuts: &[&[V]]) {
    let pts = slab.field(c"pts");
    if slab.flag(c"hole") || !(3..=2048).contains(&pts.count()) {
        return;
    }
    let thick = clamp(slab.number(c"thickness", 4.), 0.01, 12000.);
    let z = base + slab.num(c"top");
    let q = ring_vec(pts);
    let rgb = out.material(c"surface", 12894648);
    let mut profile = SheetProfile::new(&q).openings(slab_openings(out.plan(), slab));
    for &ring in added_cuts {
        profile.cut(ring);
    }
    out.sheet(&profile, z, thick, rgb);

    let footing = slab.field(c"footing");
    let depth = footing.num(c"depth") - thick;
    let width = footing.num(c"width");
    if !(depth > 0. && width > 0. && layer_visible(out.plan(), c"footings", true)) {
        return;
    }
    let offset = footing.num(c"offset");
    let mut outer = vec![V::default(); q.len()];
    if !offset_outline(&q, -offset, &mut outer) {
        outer.copy_from_slice(&q);
    }
    let mut inner = vec![V::default(); q.len()];
    let cut = offset_outline(&q, width - offset, &mut inner);
    let mut footing_shape = SheetProfile::new(&outer);
    if cut {
        footing_shape.cut(&inner);
    }
    out.sheet(&footing_shape, z - thick, depth, rgb);

    let cw = footing.num(c"chamferWidth");
    let ch = clamp(footing.num(c"chamferHeight"), 0., depth);
    if cut && cw > 0.01 && ch > 0.01 {
        let mut taper = vec![V::default(); q.len()];
        if offset_outline(&inner, cw, &mut taper) {
            for i in 0..inner.len() {
                let j = (i + 1) % inner.len();
                out.quad(
                    xyz(inner[i], z - thick - ch),
                    xyz(inner[j], z - thick - ch),
                    xyz(taper[j], z - thick),
                    xyz(taper[i], z - thick),
                    rgb,
                );
            }
        }
    }
}

/* The floor elevation denotes the walking surface. A raised finish builds up
from the original subfloor. A sunken platform drops the structure too. */

unsafe fn room_platform(
    s: *mut Scene,
    r: &Room,
    holes: *mut Json,
    top: f64,
    upper: bool,
    slab0: bool,
    garage: bool,
) {
    let base: f64 = num((*s).level, c"elevation".as_ptr().cast_mut());
    let below: f64 = fmin(top, base);
    let thickness: f64 = fmax(
        0.125f64,
        number(
            get(r.tag, c"structure".as_ptr().cast_mut()),
            c"floorFinish".as_ptr().cast_mut(),
            0.75f64,
        ),
    );
    let bottom: f64 = below - number((*s).level, c"floorThickness".as_ptr().cast_mut(), 12.0f64);
    let finish0: u32 = finish(
        s,
        r.tag,
        c"floor".as_ptr().cast_mut(),
        (if (garage as i32) != 0 {
            12368562
        } else {
            14137487
        }) as u32,
    );
    if (garage as i32) != 0 || (slab0 as i32) != 0 {
        let mut depth: f64 = number(
            get((*s).plan, c"foundation".as_ptr().cast_mut()),
            c"slabThickness".as_ptr().cast_mut(),
            4.0f64,
        );
        if !garage && top >= base - 0.001f64 {
            depth = 0.0625f64;
        }
        surface(
            s,
            room_ring(r),
            top,
            (top - below) + depth,
            null_mut::<Json>(),
            finish0,
            holes,
        );
    } else if !upper {
        surface(
            s,
            room_ring(r),
            top,
            (top - below) + 4.0f64,
            null_mut::<Json>(),
            finish0,
            holes,
        );
    } else {
        let joist_top: f64 = below - (if top > base { 0.75f64 } else { thickness });
        if joist_top > bottom + 0.01f64 {
            let lumber: u32 = surface_finish(
                s,
                r.tag,
                c"structure".as_ptr().cast_mut(),
                c"floor-structure".as_ptr().cast_mut(),
                14270618u32,
            );
            surface(
                s,
                room_ring(r),
                joist_top,
                joist_top - bottom,
                null_mut::<Json>(),
                lumber,
                holes,
            );
        }
        surface(
            s,
            room_ring(r),
            top,
            top - joist_top,
            null_mut::<Json>(),
            finish0,
            holes,
        );
    }
    let wall_bottom: f64 = if (upper as i32) != 0 {
        (base - num((*s).level, c"floorThickness".as_ptr().cast_mut()))
    } else {
        base
    };
    let ring = room_ring(r);
    let sides = view(r.edges, r.n);
    let edges = face_edges((*s).faces);
    if sides.is_empty() || top >= wall_bottom - 0.01f64 {
        return;
    }
    {
        let mut j: usize = 0;
        'cycle1: while j < sides.len() {
            {
                let Some(edge) = side_stretch(edges, sides[j]) else {
                    j += 1;
                    continue 'cycle1;
                };
                let wall: *mut Json = edge.wall;
                let a: V = ring[j];
                let b: V = ring[(j + 1) % ring.len()];
                if dist(a, b) < 0.01f64
                    || !object_visible((*s).plan, wall, c"walls".as_ptr().cast_mut(), true)
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let divider: bool = (is(
                    wall,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        wall,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        wall,
                        c"kind".as_ptr().cast_mut(),
                        c"deck-railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0;
                let mut slot: [i8; 128] = [0; 128];
                face_slot(
                    (*s).faces,
                    wall,
                    edge.left == (*s).room,
                    (*s).room,
                    &raw mut slot as *mut i8,
                );
                let mat: u32 = if (divider as i32) != 0 {
                    finish0
                } else {
                    finish(s, wall, &raw mut slot as *mut i8, 16052454u32)
                };
                quad(
                    s,
                    xyz(a, top),
                    xyz(b, top),
                    xyz(b, wall_bottom),
                    xyz(a, wall_bottom),
                    mat,
                );
            }
            j += 1;
        }
    }
}

fn foundation_objects(
    out: &mut SceneOutput<'_>,
    level: PlanRef<'_>,
    graph: FaceView<'_>,
    library: PlanRef<'_>,
    loaded: PlanRef<'_>,
) {
    let plan = out.plan();
    let f = plan.field(c"foundation");
    let base = level.num(c"elevation");
    if !out.framing() {
        for (i, slab) in plan.field(c"slabs").children().enumerate() {
            if slab.is(c"levelId", level.id()) && item_visible(plan, c"slabs", slab, c"slabs", true)
            {
                out.part(c"slabs", Some(i as i32), c"slabs");
                slab_model(out, slab, base, &[]);
            }
        }
        for (i, pier) in plan.field(c"piers").children().enumerate() {
            if !pier.is(c"levelId", level.id())
                || !item_visible(plan, c"piers", pier, c"footings", true)
            {
                continue;
            }
            out.part(c"piers", Some(i as i32), c"footings");
            let outline = PierOutline::read(pier);
            let z = base + pier.num(c"top");
            let height = pier.number(
                c"height",
                if pier.is(c"shape", c"square") {
                    8.
                } else {
                    24.
                },
            );
            let surface = out.material(c"surface", 12368562);
            let body = out.material(c"body", surface);
            out.sheet(&SheetProfile::new(outline.points()), z, height, body);
        }
    }
    if !f.flag(c"built") || !item_visible(plan, c"foundation", f, c"foundation", true) {
        return;
    }
    out.part(c"foundation", None, c"foundation");
    if f.is(c"type", c"slab") && !out.framing() && level.same_node(first_site_floor(plan)) {
        let layout = footing_layout(loaded, plan);
        let mut garages = Vec::new();
        let profiles = RoomProfiles::new(
            library,
            if library.is_null() { loaded } else { library },
            plan,
        );
        let tags = plan.field(c"roomTags");
        for (i, room) in graph.rooms().iter().enumerate() {
            let tag = tags.resolve_child(room.tag);
            if (profiles.kind(tag) == c"garage" && f.number(c"garageDrop", 4.) > 0.)
                || floor_adjustment(tag) < -0.001
            {
                garages.push(graph.corners(i as i32));
            }
        }
        let floor = base
            - if layer_visible(plan, c"floors", true) {
                0.0625
            } else {
                0.
            };
        for points in layout.outlines {
            let ring = owned_ring(points);
            let slab = foundation_slab(plan, ring.view());
            slab_model(out, slab.view(), floor, &garages);
        }
        if layer_visible(plan, c"footings", true) {
            let w = f.number(c"footingWidth", 16.);
            let bottom = base - f.number(c"slabEdgeDepth", 20.);
            let top = base - f.number(c"slabThickness", 4.);
            for [a, b] in layout.bearing {
                let concrete = out.material(c"surface", 11184294);
                out.beam(a, b, w, bottom, top, concrete);
            }
        }
    } else if f.is(c"type", c"piers") && f.is(c"levelId", level.id()) {
        let layout = footing_layout(loaded, plan);
        let z = base + level.num(c"height");
        let d = f.number(c"pierDiameter", 12.);
        let concrete = fmin(
            plan.settings().number(c"grade", site_grade(plan)) + 8.,
            z - 11.25,
        );
        for [a, b] in layout.beams {
            let wood = out.material(c"beam", 12360046);
            out.beam(a, b, 4.5, z - 9.25, z, wood);
        }
        let width = pad_width(f);
        for center in layout.posts {
            if layer_visible(plan, c"footings", true) {
                let pad = out.material(c"footing", 12039339);
                out.block(
                    footprint_points(center, 0., width, width),
                    base - f.number(c"footingDepth", 8.),
                    base,
                    pad,
                );
            }
            if concrete > base {
                let outline = PierOutline::round(center, d);
                let color = out.material(c"pier", 12236462);
                out.sheet(
                    &SheetProfile::new(outline.points()),
                    concrete,
                    concrete - base,
                    color,
                );
            }
            let post = out.material(c"post", 12031593);
            out.block(
                footprint_points(center, 0., 5.5, 5.5),
                concrete,
                z - 9.25,
                post,
            );
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Vertical {
    pub s: *mut Scene,
    pub origin: V,
    pub along: V,
    pub in_: V,
}
fn local_vertical(frame: &Vertical, q: V3) -> V3 {
    return xyz(
        add(
            frame.origin,
            add(mul(frame.along, q.x), mul(frame.in_, q.y)),
        ),
        q.z,
    );
}

/// # Safety
/// `ctx` must point to the live transform of a [`vertical_panel`] call.
unsafe extern "C" fn local_face(ctx: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: the panel registers its transform with this sink. The copy
    // keeps no borrow alive while the outer sink runs.
    let frame = unsafe { *ctx.cast::<Vertical>() };
    let [a, b, c] = [a, b, c].map(|p| local_vertical(&frame, p));
    // SAFETY: the transform holds a live scene.
    unsafe { tri(frame.s, a, b, c, rgb) };
}

unsafe fn vertical_panel(
    s: *mut Scene,
    c: V,
    axis: V,
    normal: V,
    q: &[V],
    holes: *mut Json,
    depth: f64,
    rgb: u32,
) {
    let mut transform: Vertical = Vertical {
        s: s,
        origin: c,
        along: axis,
        in_: normal,
    };
    if (*s).section_solid {
        (*s).cut_index += 1;
    }
    let mut copy0: Scene = *s;
    copy0.user = &raw mut transform as *mut c_void;
    copy0.triangle = Triangle::new(local_face);
    surface(
        &raw mut copy0,
        q,
        depth,
        depth,
        null_mut::<Json>(),
        rgb,
        holes,
    );
}

unsafe fn local_box(f: Vertical, x: f64, x1: f64, y: f64, y1: f64, z: f64, z1: f64, rgb: u32) {
    let c: V = add(f.origin, mul(f.in_, (z + z1) * 0.5f64));
    beam(
        f.s,
        add(c, mul(f.along, x)),
        add(c, mul(f.along, x1)),
        z1 - z,
        y,
        y1,
        rgb,
    );
}

unsafe fn dormer_body(s: *mut Scene, r: *mut Json, o: *mut Json, data: PlanRef<'_>) {
    let front = data.field(c"front");
    let n: i32 = front.count();
    if n < 3 || n > 32 {
        return;
    }
    let c: V = pt(o, c"at".as_ptr().cast_mut());
    let u: V = unit(pt(r, c"up".as_ptr().cast_mut()));
    let a: V = perp(u);
    let h: f64 = data.num(c"base");
    let plate: f64 = data.num(c"plate");
    let span: f64 = data.num(c"cheek");
    let edge: f64 = roof_z(r, add(c, mul(u, span)));
    let half: f64 = fmax(12.0f64, number(o, c"width".as_ptr().cast_mut(), 66.0f64)) * 0.5f64;
    let ww: f64 = data.num(c"windowWidth") * 0.5f64;
    let wh: f64 = data.num(c"windowHeight");
    let f = ring_vec(front);
    let side: [V; 4] = [
        V {
            x: 0.0f64,
            y: h - 1.5f64,
        },
        V {
            x: span,
            y: edge - 1.5f64,
        },
        V { x: span, y: edge },
        V {
            x: 0.0f64,
            y: plate,
        },
    ];
    let paint: u32 = surface_finish(
        s,
        o,
        c"walls".as_ptr().cast_mut(),
        exterior_finish((*s).lib, (*s).plan, (*s).faces),
        15657180u32,
    );
    let sill: f64 = data.num(c"sill");
    let top: f64 = sill + wh;
    let mut holes: *mut Json = null_mut::<Json>();
    if ww > 0.0f64 {
        let opening: [V; 4] = [
            V { x: -ww, y: sill },
            V { x: ww, y: sill },
            V { x: ww, y: top },
            V { x: -ww, y: top },
        ];
        holes = node(ARRAY);
        push(holes, ring_points(&opening));
    }
    vertical_panel(s, c, a, u, &f, holes, 4.5f64, paint);
    drop(holes);
    {
        let mut sign: i32 = -1i32;
        while sign <= 1 {
            vertical_panel(
                s,
                add(c, mul(a, (sign as f64) * half)),
                u,
                mul(a, -sign as f64),
                &side,
                null_mut::<Json>(),
                4.5f64,
                paint,
            );
            sign += 2;
        }
    }
    if ww <= 0.0f64 {
        return;
    }
    let frame: u32 = finish(s, o, c"frame".as_ptr().cast_mut(), 16052972u32);
    let trim: u32 = finish(s, o, c"trim".as_ptr().cast_mut(), 16645111u32);
    let mut v0: Vertical = Vertical {
        s: s,
        origin: c,
        along: a,
        in_: u,
    };
    local_box(v0, -ww, (-ww) + 2.0f64, sill, top, 0.5f64, 3.0f64, frame);
    local_box(v0, ww - 2.0f64, ww, sill, top, 0.5f64, 3.0f64, frame);
    local_box(
        v0,
        (-ww) + 2.0f64,
        ww - 2.0f64,
        sill,
        sill + 2.0f64,
        0.5f64,
        3.0f64,
        frame,
    );
    local_box(
        v0,
        (-ww) + 2.0f64,
        ww - 2.0f64,
        top - 2.0f64,
        top,
        0.5f64,
        3.0f64,
        frame,
    );
    local_box(
        v0,
        (-ww) + 2.0f64,
        ww - 2.0f64,
        (sill + wh * 0.5f64) - 0.75f64,
        sill + wh * 0.5f64 + 0.75f64,
        0.3f64,
        2.5f64,
        frame,
    );
    local_box(
        v0,
        (-ww) - 3.0f64,
        -ww,
        sill - 1.0f64,
        top + 3.0f64,
        -0.75f64,
        0.0f64,
        trim,
    );
    local_box(
        v0,
        ww,
        ww + 3.0f64,
        sill - 1.0f64,
        top + 3.0f64,
        -0.75f64,
        0.0f64,
        trim,
    );
    local_box(v0, -ww, ww, top, top + 3.0f64, -0.75f64, 0.0f64, trim);
    local_box(
        v0,
        (-ww) - 4.0f64,
        ww + 4.0f64,
        sill - 1.5f64,
        sill,
        -1.75f64,
        1.0f64,
        trim,
    );
    let mut glass: Scene = *s;
    if !(*s).glass.is_null() {
        glass.triangle = (*s).glass;
    }
    v0.s = &raw mut glass;
    local_box(
        v0,
        (-ww) + 2.0f64,
        ww - 2.0f64,
        sill + 2.0f64,
        top - 2.0f64,
        1.6f64,
        1.85f64,
        finish(s, o, c"glass".as_ptr().cast_mut(), 11388626u32),
    );
}

unsafe fn skylight_point(r: *mut Json, p: V, z: f64) -> V3 {
    let slope: f64 = num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64;
    let d: f64 = z / hypot(1.0f64, slope);
    return xyz(
        sub(p, mul(pt(r, c"up".as_ptr().cast_mut()), slope * d)),
        roof_z(r, p) + d,
    );
}

/// Faces of one rim segment between its lower ring `a` and upper ring `b`:
/// the top, the bottom, the inside and the outside.
fn rim_faces(a: [V3; 4], b: [V3; 4]) -> [[V3; 4]; 4] {
    [
        b,
        [a[0], a[3], a[2], a[1]],
        [a[0], a[1], b[1], b[0]],
        [a[3], b[3], b[2], a[2]],
    ]
}

unsafe fn skylight_rim(
    s: *mut Scene,
    r: *mut Json,
    q: &[V],
    thickness: f64,
    lo: f64,
    hi: f64,
    color0: u32,
) {
    let mut out = vec![V::default(); q.len()];
    if !offset_outline(q, -thickness, &mut out) {
        return;
    }
    for i in 0..q.len() {
        let j = (i + 1) % q.len();
        let corners = [q[i], q[j], out[j], out[i]];
        let a = corners.map(|p| skylight_point(r, p, lo));
        let b = corners.map(|p| skylight_point(r, p, hi));
        for [p0, p1, p2, p3] in rim_faces(a, b) {
            quad(s, p0, p1, p2, p3, color0);
        }
    }
}

unsafe fn roof_windows(
    s: *mut Scene,
    level: *mut Json,
    rooms: *mut Faces,
    ceiling_holes: *mut *mut Json,
) {
    let p: *mut Json = (*s).plan;
    let dormers: *mut Json = get(p, c"dormers".as_ptr().cast_mut());
    let sky: *mut Json = get(p, c"skylights".as_ptr().cast_mut());
    if (*s).framing {
        return;
    }
    if !(*s).omit_roofs {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(dormers) {
                {
                    let dm: *mut Json = at(dormers, i);
                    if !is(dm, c"levelId".as_ptr().cast_mut(), id(level))
                        || !object_visible(p, dm, c"roof".as_ptr().cast_mut(), true)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let r: *mut Json = roof_at(
                        p,
                        id(level),
                        pt(dm, c"at".as_ptr().cast_mut()),
                        text(dm, c"planeId".as_ptr().cast_mut()),
                    );
                    let model = build_dormer(
                        PlanRef::from_raw(p),
                        PlanRef::from_raw(dm),
                        PlanRef::from_raw(r),
                    );
                    scene_part(s, dm, c"roof".as_ptr().cast_mut());
                    if let Some(model) = model {
                        dormer_body(s, r, dm, model.view());
                    }
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(sky) {
            {
                let o: *mut Json = at(sky, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let c: V = pt(o, c"center".as_ptr().cast_mut());
                let r: *mut Json =
                    roof_at(p, id(level), c, text(o, c"planeId".as_ptr().cast_mut()));
                if r.is_null() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let outline = SkyOutline::read(PlanRef::from_raw(o), PlanRef::from_raw(r));
                let q = outline.points();
                let n = q.len();
                scene_part(s, o, c"roof".as_ptr().cast_mut());
                if !(*s).omit_roofs
                    && !flag(o, c"hole".as_ptr().cast_mut())
                    && (object_visible(p, o, c"roof".as_ptr().cast_mut(), true) as i32) != 0
                {
                    let z: f64 = clamp(
                        number(o, c"curb".as_ptr().cast_mut(), 5.0f64),
                        0.25f64,
                        96.0f64,
                    );
                    let frame: u32 = finish(s, o, c"frame".as_ptr().cast_mut(), 4801080u32);
                    let mut inset = vec![V::default(); n];
                    if !offset_outline(q, 1.25f64, &mut inset) {
                        inset.copy_from_slice(q);
                    }
                    skylight_rim(s, r, q, 1.5f64, -0.5f64, z, frame);
                    skylight_rim(s, r, &inset, 3.25f64, z, z + 1.5f64, frame);
                    let mut glass: Scene = *s;
                    if !(*s).glass.is_null() {
                        glass.triangle = (*s).glass;
                    }
                    {
                        let mut j: usize = 0;
                        while j < n {
                            tri(
                                &raw mut glass,
                                skylight_point(r, c, z + 0.9f64),
                                skylight_point(r, inset[j], z + 0.9f64),
                                skylight_point(r, inset[(j + 1) % n], z + 0.9f64),
                                finish(s, o, c"glass".as_ptr().cast_mut(), 8888236u32),
                            );
                            j += 1;
                        }
                    }
                }
                if !(*s).ceilings
                    || !visible(p, c"ceilings".as_ptr().cast_mut(), true)
                    || !flag(o, c"shaft".as_ptr().cast_mut())
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if (*ceiling_holes).is_null() {
                    (*ceiling_holes) = node(ARRAY);
                }
                push(*ceiling_holes, ring_points(q));
                let at0: i32 = room_at(rooms, c);
                let base: f64 = num(level, c"elevation".as_ptr().cast_mut())
                    + ceiling_base(rooms, at0, num(level, c"height".as_ptr().cast_mut()));
                let paint: u32 = finish(
                    s,
                    o,
                    c"shaft".as_ptr().cast_mut(),
                    plan_color(
                        (*s).lib,
                        (*s).plan,
                        text(settings(p), c"roofCeilingMaterial".as_ptr().cast_mut()),
                        16776437u32,
                    ),
                );
                {
                    let mut j: usize = 0;
                    'cycle4: while j < n {
                        {
                            let a: V = q[j];
                            let b: V = q[(j + 1) % n];
                            let za: f64 = roof_z(r, a) - num(r, c"thickness".as_ptr().cast_mut());
                            let zb: f64 = roof_z(r, b) - num(r, c"thickness".as_ptr().cast_mut());
                            if fmax(za, zb) <= base {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            quad(
                                s,
                                xyz(a, base),
                                xyz(b, base),
                                xyz(b, fmax(zb, base)),
                                xyz(a, fmax(za, base)),
                                paint,
                            );
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn gutter_pipe(s: *mut Scene, e: RoofSegment<'_>, end: bool, grade: f64, paint: u32) {
    let along0: V = perp(e.out);
    let corner: V = if (end as i32) != 0 { e.b } else { e.a };
    let mut inset: f64 = fmin(dist(e.a, e.b) * 0.4f64, 12.0f64);
    if !e.wall.is_null() {
        let u: V = unit(e.wall.direction());
        let x: f64 = dot(sub(corner, e.wall.point(c"a")), u);
        inset = fmin(
            dist(e.a, e.b) * 0.4f64,
            fmax(0.0f64, fmax(-x, x - length(e.wall.direction()))) + 4.0f64,
        );
    }
    let p: V = add(
        corner,
        mul(along0, if (end as i32) != 0 { (-inset) } else { inset }),
    );
    let a: V = add(p, mul(e.out, 3.5f64));
    let b: V = add(p, mul(e.out, 2.0f64 - e.overhang));
    let z: f64 = (e.ha + e.hb) * 0.5f64 - 4.0f64;
    let h: f64 = z - fmax(8.0f64, 0.4f64 * e.overhang);
    if h <= grade + 9.0f64 {
        return;
    }
    beam(
        s,
        sub(a, along0),
        add(a, along0),
        3.0f64,
        z - 4.0f64,
        z,
        paint,
    );
    pitched_beam(s, a, b, z - 2.0f64, h, 3.0f64, 3.0f64, paint);
    beam(
        s,
        sub(b, along0),
        add(b, along0),
        3.0f64,
        grade + 6.0f64,
        h,
        paint,
    );
    pitched_beam(
        s,
        b,
        add(b, mul(e.out, 8.0f64)),
        grade + 9.0f64,
        grade + 5.0f64,
        3.0f64,
        3.0f64,
        paint,
    );
}

/// Gutter cross section: distance out from the fascia, height below the
/// roof edge.
fn gutter_section(half_round: bool) -> Vec<V> {
    if half_round {
        return (0..=16)
            .map(|k| {
                let a = (std::f64::consts::PI * f64::from(k)) / 16.0;
                v(4.0 - 3.0 * cos(a), -1.25 - 3.0 * sin(a))
            })
            .collect();
    }
    [
        (1.0, -0.75),
        (1.0, -5.0),
        (4.1, -5.0),
        (4.1, -4.4),
        (4.6, -4.2),
        (4.75, -3.4),
        (5.5, -2.8),
        (5.7, -2.25),
        (6.1, -2.25),
        (6.1, -1.1),
        (5.25, -1.1),
    ]
    .map(|(x, y)| v(x, y))
    .to_vec()
}

unsafe fn gutter_model(s: *mut Scene, e: RoofSegment<'_>, paint: u32) {
    let cfg: *mut Json = settings((*s).plan);
    let section = gutter_section(is(
        cfg,
        c"roofGutterStyle".as_ptr().cast_mut(),
        c"half-round".as_ptr().cast_mut(),
    ));
    let mut prev: [V3; 2] = [V3::default(); 2];
    for (j, &v0) in section.iter().enumerate() {
        let x: V3 = xyz(add(e.a, mul(e.ma, v0.x)), e.ha + v0.y);
        let y: V3 = xyz(add(e.b, mul(e.mb, v0.x)), e.hb + v0.y);
        if j != 0 {
            quad(s, prev[0], prev[1], y, x, paint);
            if e.down_a {
                tri(
                    s,
                    xyz(add(e.a, mul(e.ma, 3.5f64)), e.ha - 2.5f64),
                    prev[0],
                    x,
                    paint,
                );
            }
            if e.down_b {
                tri(
                    s,
                    xyz(add(e.b, mul(e.mb, 3.5f64)), e.hb - 2.5f64),
                    y,
                    prev[1],
                    paint,
                );
            }
        }
        prev[0] = x;
        prev[1] = y;
    }
    let grade: f64 = number(
        cfg,
        c"grade".as_ptr().cast_mut(),
        number(
            get((*s).plan, c"foundation".as_ptr().cast_mut()),
            c"grade".as_ptr().cast_mut(),
            -12i32 as f64,
        ),
    );
    if e.down_a {
        gutter_pipe(s, e, false, grade, paint);
    }
    if e.down_b {
        gutter_pipe(s, e, true, grade, paint);
    }
}

unsafe fn roof_trim(s: *mut Scene, level: *mut Json) {
    if ((*s).omit_roofs as i32) != 0 || ((*s).framing as i32) != 0 {
        return;
    }
    let p: *mut Json = (*s).plan;
    let cfg: *mut Json = settings(p);
    // SAFETY: the scene owns a stable drawing throughout this pass.
    let plan = PlanRef::from_raw(p);
    for e in roof_segments(plan, PlanRef::from_raw(level)) {
        let r = e.plane.as_ptr().cast_mut();
        let opt: *mut Json = get(r, c"options".as_ptr().cast_mut());
        let owner: *mut Json = if !get(r, c"dormerId".as_ptr().cast_mut()).is_null() {
            find_id(
                get(p, c"dormers".as_ptr().cast_mut()),
                text(r, c"dormerId".as_ptr().cast_mut()),
            )
        } else {
            r
        };
        if !object_visible(p, owner, c"roof".as_ptr().cast_mut(), true) {
            continue;
        }
        let u: V = e.out;
        let axis: V = perp(u);
        let fascia: u32 = finish(
            s,
            owner,
            c"fascia".as_ptr().cast_mut(),
            plan_color(
                (*s).lib,
                (*s).plan,
                text(cfg, c"roofFasciaMaterial".as_ptr().cast_mut()),
                16118764u32,
            ),
        );
        let soffit: u32 = finish(
            s,
            owner,
            c"soffit".as_ptr().cast_mut(),
            plan_color(
                (*s).lib,
                (*s).plan,
                text(cfg, c"roofSoffitMaterial".as_ptr().cast_mut()),
                15856105u32,
            ),
        );
        let cover: u32 = finish(
            s,
            r,
            c"surface".as_ptr().cast_mut(),
            plan_color(
                (*s).lib,
                (*s).plan,
                text(r, c"material".as_ptr().cast_mut()),
                6510161u32,
            ),
        );
        if e.kind == RoofBoundary::Ridge || e.kind == RoofBoundary::Hip {
            if !roof_feature(plan.settings(), e.plane, c"ridgeCaps") {
                continue;
            }
            {
                let mut k: i32 = -1i32;
                while k <= 1 {
                    {
                        let face = if k < 0 { e.plane } else { e.other };
                        let a: V = add(e.a, mul(u, (k as f64) * 5.5f64));
                        let b: V = add(e.b, mul(u, (k as f64) * 5.5f64));
                        quad(
                            s,
                            xyz(e.a, e.ha + 1.0f64),
                            xyz(e.b, e.hb + 1.0f64),
                            xyz(b, roof_elevation(face, b) + 0.25f64),
                            xyz(a, roof_elevation(face, a) + 0.25f64),
                            cover,
                        );
                    }
                    k += 2;
                }
            }
            continue;
        }
        if !e.kind.perimeter() {
            continue;
        }
        let h: f64 = clamp(
            plan.settings().number(c"fasciaHeight", 7.25f64),
            1.0f64,
            120.0f64,
        );
        let square: bool = is(
            if !get(opt, c"cut".as_ptr().cast_mut()).is_null() {
                opt
            } else {
                cfg
            },
            if !get(opt, c"cut".as_ptr().cast_mut()).is_null() {
                c"cut".as_ptr().cast_mut()
            } else {
                c"roofCut".as_ptr().cast_mut()
            },
            c"square".as_ptr().cast_mut(),
        );
        let swing: f64 = if (square as i32) != 0 && e.kind == RoofBoundary::Eave {
            ((h * e.plane.num(c"pitch")) / 12.0f64)
        } else {
            0.0f64
        };
        let dh: f64 = if swing > 0.0f64 {
            (h / hypot(1.0f64, e.plane.num(c"pitch") / 12.0f64))
        } else {
            h
        };
        let a: V = add(e.a, mul(u, 0.5f64));
        let b: V = add(e.b, mul(u, 0.5f64));
        if swing == 0.0 {
            pitched_beam(s, a, b, e.ha, e.hb, 1.0f64, dh, fascia);
        } else {
            let ha: V = add(e.a, u);
            let hb: V = add(e.b, u);
            let shift: V = mul(u, ((-dh) * e.plane.num(c"pitch")) / 12.0f64);
            let q: [V; 4] = [e.a, e.b, hb, ha];
            let z: [f64; 4] = [e.ha, e.hb, e.hb, e.ha];
            {
                let mut k: i32 = 0;
                while k < 4 {
                    {
                        let j: i32 = (k + 1) % 4;
                        quad(
                            s,
                            xyz(q[k as usize], z[k as usize]),
                            xyz(q[j as usize], z[j as usize]),
                            xyz(add(q[j as usize], shift), z[j as usize] - dh),
                            xyz(add(q[k as usize], shift), z[k as usize] - dh),
                            fascia,
                        );
                    }
                    k += 1;
                }
            }
            quad(
                s,
                xyz(add(ha, shift), e.ha - dh),
                xyz(add(hb, shift), e.hb - dh),
                xyz(add(e.b, shift), e.hb - dh),
                xyz(add(e.a, shift), e.ha - dh),
                fascia,
            );
        }
        if e.kind != RoofBoundary::Top && roof_feature(plan.settings(), e.plane, c"shadowBoards") {
            pitched_beam(
                s,
                add(a, u),
                add(b, u),
                e.ha + 0.5f64,
                e.hb + 0.5f64,
                1.0f64,
                plan.settings().number(c"roofShadowBoardHeight", 3.5f64),
                fascia,
            );
        }
        if e.kind == RoofBoundary::Top && get(r, c"dormerId".as_ptr().cast_mut()).is_null() {
            let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
            {
                let mut j: i32 = 0;
                'cycle4: while j < count(planes) {
                    {
                        let other: *mut Json = at(planes, j);
                        if r == other
                            || !is(other, c"levelId".as_ptr().cast_mut(), id(level))
                            || !get(other, c"dormerId".as_ptr().cast_mut()).is_null()
                        {
                            {
                                j += 1;
                                continue 'cycle4;
                            }
                        }
                        let spans = ring_intervals(
                            PlanRef::from_raw(other).field(c"outline"),
                            e.a,
                            axis,
                            0.0f64,
                            dist(e.a, e.b),
                            64,
                        );
                        {
                            {
                                for span in spans {
                                    let x: V = add(e.a, mul(axis, span.lo));
                                    let y: V = add(e.a, mul(axis, span.hi));
                                    let h0: f64 = roof_z(other, x)
                                        - num(other, c"thickness".as_ptr().cast_mut());
                                    let h1: f64 = roof_z(other, y)
                                        - num(other, c"thickness".as_ptr().cast_mut());
                                    if fmax(h0, h1) > e.ha + 0.5f64 {
                                        quad(
                                            s,
                                            xyz(x, e.ha),
                                            xyz(y, e.ha),
                                            xyz(y, fmax(h1, e.ha)),
                                            xyz(x, fmax(h0, e.ha)),
                                            15657180u32,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    j += 1;
                }
            }
        }
        if e.kind != RoofBoundary::Eave {
            continue;
        }
        if e.gutter {
            gutter_model(
                s,
                e,
                finish(
                    s,
                    owner,
                    c"gutter".as_ptr().cast_mut(),
                    plan_color(
                        (*s).lib,
                        (*s).plan,
                        text(cfg, c"roofGutterMaterial".as_ptr().cast_mut()),
                        16185078u32,
                    ),
                ),
            );
        }
        if e.overhang < 0.05f64 || !get(r, c"dormerId".as_ptr().cast_mut()).is_null() {
            continue;
        }
        let mut start: V = e.a;
        let mut end: V = e.b;
        if roof_feature(plan.settings(), e.plane, c"flushEave") && !e.wall.is_null() {
            let lo: V = e.wall.point(c"a");
            let hi: V = e.wall.point(c"b");
            let x: f64 = dot(sub(lo, e.a), axis);
            let y: f64 = dot(sub(hi, e.a), axis);
            start = add(
                start,
                mul(
                    axis,
                    fmax(0.0f64, fmin(x, y) - e.wall.num(c"thickness") * 0.5f64),
                ),
            );
            end = sub(
                end,
                mul(
                    axis,
                    fmax(
                        0.0f64,
                        dist(e.a, e.b) - fmax(x, y) - e.wall.num(c"thickness") * 0.5f64,
                    ),
                ),
            );
        }
        let x: V = sub(start, mul(u, e.overhang));
        let y: V = sub(end, mul(u, e.overhang));
        let boxed: bool = !is(
            if !get(opt, c"soffit".as_ptr().cast_mut()).is_null() {
                opt
            } else {
                cfg
            },
            c"soffit".as_ptr().cast_mut(),
            c"sloped".as_ptr().cast_mut(),
        );
        let edge: f64 = e.ha - fmax(e.plane.num(c"thickness"), h);
        let wall: f64 = if (boxed as i32) != 0 {
            edge
        } else {
            (roof_elevation(e.plane, x) - e.plane.num(c"thickness"))
        };
        if !roof_feature(plan.settings(), e.plane, c"rafterTails") || (boxed as i32) != 0 {
            quad(
                s,
                xyz(start, edge),
                xyz(end, edge),
                xyz(y, wall),
                xyz(x, wall),
                soffit,
            );
            if boxed {
                let walltop: f64 = roof_elevation(e.plane, x) - e.plane.num(c"thickness");
                tri(s, xyz(start, edge), xyz(x, wall), xyz(x, walltop), soffit);
                tri(s, xyz(end, edge), xyz(y, walltop), xyz(y, wall), soffit);
            }
        }
        if roof_feature(plan.settings(), e.plane, c"frieze")
            && !e.wall.field(c"roof").flag(c"noFrieze")
        {
            let side: V = mul(u, 0.5f64);
            pitched_beam(
                s,
                add(x, side),
                add(y, side),
                wall,
                wall,
                1.0f64,
                plan.settings().number(c"roofFriezeHeight", 7.25f64),
                fascia,
            );
        }
        if roof_feature(plan.settings(), e.plane, c"rafterTails") {
            let extra: f64 = plan.settings().number(c"roofRafterTailLength", 8.0f64);
            let spacing: f64 = clamp(
                plan.settings().number(c"rafterSpacing", 24.0f64),
                4.0f64,
                120.0f64,
            );
            {
                let mut t: f64 = spacing * 0.5f64;
                while t < e.span && t < spacing * 2048.0f64 {
                    {
                        let from: V = add(e.a, mul(axis, t));
                        let tail: V = add(from, mul(u, extra));
                        let to: V = sub(from, mul(u, e.overhang));
                        pitched_beam(
                            s,
                            tail,
                            to,
                            roof_elevation(e.plane, tail) - 1.0f64,
                            roof_elevation(e.plane, to) - 1.0f64,
                            1.5f64,
                            e.plane.number(c"rafterDepth", 7.25f64),
                            12424810u32,
                        );
                    }
                    t += spacing;
                }
            }
        }
    }
}

/// Identities are only compared. Keep a copy of the geometry needed by
/// later object visits, so a hidden wall is never read through its address.
#[derive(Default)]
struct Hidden(std::collections::BTreeMap<*mut Json, CameraWall>);

impl Hidden {
    fn facing(walls: PlanRef<'_>, faces: FaceView<'_>, eye: V) -> Self {
        if faces.edges().is_empty() {
            return Self::default();
        }
        let index: std::collections::HashMap<_, _> = walls
            .children()
            .map(|w| (w.as_ptr().cast_mut(), w))
            .collect();
        let mut hidden = Self::default();
        for &edge in faces.edges() {
            if let Some(&wall) = index.get(&edge.wall) {
                if faces_camera(edge, wall, eye) {
                    hidden
                        .0
                        .entry(edge.wall)
                        .or_insert_with(|| CameraWall::from_wall(wall));
                }
            }
        }
        hidden
    }

    fn contains(&self, wall: *mut Json) -> bool {
        self.0.contains_key(&wall)
    }

    fn hides(&self, item: PlanRef<'_>) -> bool {
        self.0.values().any(|wall| wall.hides(item))
    }
}

/// The native scene borrows these records only during synchronous model
/// generation. Drop restores the caller's slots before releasing storage.
struct SceneGeometry {
    // A callback can reach this same scene through its user context.
    // Never hold a Rust reference to the scene across that callback.
    scene: std::ptr::NonNull<Scene>,
    _stacks: Vec<Chimney>,
    previous: (*mut Chimney, i32),
    owned_ground: Option<TerrainOwner>,
}

impl SceneGeometry {
    /// # Safety
    /// The plan and catalogs stay live and terrain access is on the editor
    /// thread or a private render job. Callbacks may read the geometry but
    /// must not free it, keep pointers to it or replace the ownership slots.
    /// The scene must stay at the same address until the guard drops,
    /// with nested guards dropped in reverse order on this thread.
    unsafe fn bind(mut ptr: std::ptr::NonNull<Scene>, terrain: bool) -> Self {
        // SAFETY: only borrow the scene to install the owned geometry.
        let scene = unsafe { ptr.as_mut() };
        let mut stacks = unsafe { scene_chimneys(scene) };
        let owned_ground = if terrain && scene.ground.is_null() && !scene.framing {
            unsafe { acquire_terrain(PlanRef::from_raw(scene.plan)) }
        } else {
            None
        };
        let previous = (scene.stacks, scene.nstacks);
        scene.nstacks = stacks.len() as i32;
        scene.stacks = if stacks.is_empty() {
            null_mut()
        } else {
            stacks.as_mut_ptr()
        };
        if let Some(field) = &owned_ground {
            scene.ground = field.as_ptr();
        }
        Self {
            scene: ptr,
            _stacks: stacks,
            previous,
            owned_ground,
        }
    }

    fn as_ptr(&self) -> *mut Scene {
        self.scene.as_ptr()
    }
}

impl Drop for SceneGeometry {
    fn drop(&mut self) {
        // SAFETY: the scene outlives this guard and no callback is active.
        let scene = unsafe { self.scene.as_mut() };
        (scene.stacks, scene.nstacks) = self.previous;
        if self.owned_ground.is_some() {
            // Detach before the last Rust owner can release the field.
            scene.ground = null_mut();
        }
    }
}

/// # Safety
/// The caller supplies an exclusive live scene, plan and native callbacks.
/// Nested draws use independent scene records. Callbacks must not invalidate
/// the drawing or retain the temporary geometry passed to them.
#[no_mangle]
pub unsafe extern "C" fn scene_build(s: *mut Scene) {
    let Some(ptr) = std::ptr::NonNull::new(s) else {
        return;
    };
    (*s).room = -1;
    (*s).level = site_floor((*s).plan);
    let geometry = SceneGeometry::bind(ptr, true);
    let p: *mut Json = (*s).plan;
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let show_site: bool = (*s).top_level.is_null()
        || num((*s).level, c"elevation".as_ptr().cast_mut())
            <= num((*s).top_level, c"elevation".as_ptr().cast_mut());
    if (show_site as i32) != 0
        && !(*s).framing
        && (*s).cut_floor.is_null()
        && !(*s).omit_roofs
        && !(*s).skip_terrain
        && ((*s).only_level.is_null() || strcmp((*s).only_level, id(site_floor(p))) == 0)
        && (visible(p, c"terrain".as_ptr().cast_mut(), true) as i32) != 0
    {
        scene_part(s, null_mut::<Json>(), c"terrain".as_ptr().cast_mut());
        terrain_mesh(p, s, None, null_mut::<c_void>());
        terrain_skirt(s);
    }
    if (show_site as i32) != 0
        && !(*s).framing
        && ((*s).only_level.is_null() || strcmp((*s).only_level, id(site_floor(p))) == 0)
    {
        landscape_model(s);
    }
    let mut joints = WallSearch::new(PlanRef::from_raw(walls));
    let cut_level: *mut Json = if !(*s).cut_floor.is_null() {
        find_id(levels, (*s).cut_floor)
    } else {
        null_mut::<Json>()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if !(*s).top_level.is_null()
                    && num(l, c"elevation".as_ptr().cast_mut())
                        > num((*s).top_level, c"elevation".as_ptr().cast_mut())
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !cut_level.is_null() {
                    if num(l, c"elevation".as_ptr().cast_mut())
                        > num(cut_level, c"elevation".as_ptr().cast_mut())
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    (*s).omit_roofs = l == cut_level;
                }
                if !(*s).only_level.is_null() && !(strcmp((*s).only_level, id(l)) == 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
                let mut f: Faces = detect(p, id(l));
                (*s).level = l;
                (*s).faces = &raw mut f;
                let mut through: *mut Json = stair_openings(p, i);
                let mut above: *mut Json = (if ((*s).ceilings as i32) != 0 {
                    stair_openings(p, i + 1)
                } else {
                    null_mut::<Json>()
                });
                stack_holes(s, &raw mut through, &raw mut above);
                (*s).section_solid = true;
                roof_windows(s, l, &raw mut f, &raw mut above);
                (*s).section_solid = false;
                let next: *mut Json = at(levels, i + 1);
                let mut upper: Option<DetectedFaces> = None;
                let mut rises: Vec<Rise> = Vec::new();
                let mut sloped: bool = false;
                {
                    let mut k: usize = 0;
                    let rooms = face_rooms(&raw const f);
                    'cycle2: while k < rooms.len() {
                        {
                            let c: *mut Json = get(rooms[k].tag, c"ceiling".as_ptr().cast_mut());
                            if (is(
                                c,
                                c"type".as_ptr().cast_mut(),
                                c"cathedral".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                || (is(
                                    c,
                                    c"type".as_ptr().cast_mut(),
                                    c"vaulted".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                sloped = true;
                                break 'cycle2;
                            }
                        }
                        k += 1;
                    }
                }
                if ((sloped as i32) != 0 || ((*s).ceilings as i32) != 0)
                    && !next.is_null()
                    && f.n != 0
                {
                    upper = Some(DetectedFaces::new(
                        PlanRef::from_raw(p),
                        PlanRef::from_raw(next).id(),
                    ));
                }
                if (*s).ceilings {
                    {
                        for r in upper.as_ref().map_or(&[][..], |found| found.rooms()) {
                            {
                                if strcmp(
                                    room_kind((*s).lib, p, r.tag),
                                    c"open-below".as_ptr().cast_mut(),
                                ) == 0
                                {
                                    if above.is_null() {
                                        above = node(ARRAY);
                                    }
                                    push(above, ring_points(room_ring(r)));
                                }
                            }
                        }
                    }
                }
                if !(*s).framing && i > 0 {
                    scene_part(s, null_mut::<Json>(), c"stairs".as_ptr().cast_mut());
                    let mut rails: RailList = RailList::default();
                    well_guards(p, i, &raw mut f, &raw mut rails);
                    render_rails(s, &mut rails);
                }
                (*s).section_solid = true;
                // SAFETY: this synchronous pass borrows the current level,
                // graph, and libraries until the triangle callbacks return.
                let (mut out, level, graph, library, loaded) = unsafe {
                    (
                        SceneOutput::bind(s, null_mut()),
                        PlanRef::from_raw(l),
                        FaceView::from_raw(&raw const f),
                        PlanRef::from_raw((*s).lib.data),
                        PlanRef::from_raw(scene_library().data),
                    )
                };
                foundation_objects(&mut out, level, graph, library, loaded);
                (*s).section_solid = false;
                if !(*s).framing {
                    scene_part(s, null_mut::<Json>(), c"moldings".as_ptr().cast_mut());
                    molding_model(s);
                    scene_part(s, null_mut::<Json>(), c"corner-trim".as_ptr().cast_mut());
                    corner_model(s);
                }
                let foundation: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
                let main_floor: bool = (flag(foundation, c"built".as_ptr().cast_mut()) as i32) != 0
                    && l == site_floor(p);
                let monolithic: bool = (main_floor as i32) != 0
                    && (is(
                        foundation,
                        c"type".as_ptr().cast_mut(),
                        c"slab".as_ptr().cast_mut(),
                    ) as i32)
                        != 0;
                {
                    let mut j: i32 = 0;
                    while j < f.n {
                        {
                            (*s).room = j;
                            let r: Room = face_rooms(&raw const f)[j as usize];
                            let mut floor_z: f64 = base + room_floor_offset(r.tag);
                            let garage: bool = (main_floor as i32) != 0
                                && strcmp(
                                    room_kind((*s).lib, p, r.tag),
                                    c"garage".as_ptr().cast_mut(),
                                ) == 0;
                            if garage {
                                floor_z -=
                                    number(foundation, c"garageDrop".as_ptr().cast_mut(), 4.0f64);
                            }
                            if is_platform(p, r.tag) {
                                scene_part(s, r.tag, c"decks".as_ptr().cast_mut());
                                if object_visible(p, r.tag, c"decks".as_ptr().cast_mut(), true) {
                                    deck_model(s, deck_layout(p, r.tag, &raw mut f, j));
                                }
                            } else if (visible(p, c"floors".as_ptr().cast_mut(), true) as i32) != 0
                                && !(strcmp(
                                    room_kind((*s).lib, p, r.tag),
                                    c"open-below".as_ptr().cast_mut(),
                                ) == 0)
                            {
                                scene_part(s, r.tag, c"floors".as_ptr().cast_mut());
                                if !(*s).framing {
                                    room_platform(
                                        s,
                                        &r,
                                        through,
                                        floor_z,
                                        i > 0,
                                        monolithic,
                                        garage,
                                    );
                                }
                            }
                            let emit: bool = ((*s).ceilings as i32) != 0
                                && !(*s).framing
                                && (visible(p, c"ceilings".as_ptr().cast_mut(), true) as i32) != 0;
                            scene_part(s, r.tag, c"ceilings".as_ptr().cast_mut());
                            let c: *mut Json = get(r.tag, c"ceiling".as_ptr().cast_mut());
                            if !(*s).framing
                                && ((emit as i32) != 0
                                    || (is(
                                        c,
                                        c"type".as_ptr().cast_mut(),
                                        c"cathedral".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                    || (is(
                                        c,
                                        c"type".as_ptr().cast_mut(),
                                        c"vaulted".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0)
                            {
                                ceiling_model(
                                    s,
                                    l,
                                    &raw mut f,
                                    j,
                                    upper.as_ref().map_or(&[][..], |found| found.rooms()),
                                    next,
                                    above,
                                    Some(&mut rises),
                                    emit,
                                    None,
                                );
                            }
                        }
                        j += 1;
                    }
                }
                (*s).room = -1i32;
                if !(*s).framing {
                    roof_profiles(p, i, &raw mut f, &mut rises);
                }
                upper = None;
                drop(through);
                drop(above);
                rises.sort_by(rise_order);
                let hidden = if (*s).hide_facing {
                    Hidden::facing(
                        PlanRef::from_raw(walls),
                        FaceView::from_raw(&raw const f),
                        (*s).camera,
                    )
                } else {
                    Hidden::default()
                };
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if is(
                                w,
                                c"kind".as_ptr().cast_mut(),
                                c"deck-railing".as_ptr().cast_mut(),
                            ) {
                                scene_part(s, w, c"decks".as_ptr().cast_mut());
                                if (is(w, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                                    && (object_visible(p, w, c"decks".as_ptr().cast_mut(), true)
                                        as i32)
                                        != 0
                                {
                                    deck_model(s, deck_railing(p, w, &raw mut f));
                                }
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            let footing: bool = is(
                                w,
                                c"kind".as_ptr().cast_mut(),
                                c"slab-footing".as_ptr().cast_mut(),
                            );
                            if ((!(*s).framing
                                || (is(
                                    w,
                                    c"kind".as_ptr().cast_mut(),
                                    c"foundation".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                || (footing as i32) != 0)
                                && (is(w, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                                && (object_visible(
                                    p,
                                    w,
                                    if (footing as i32) != 0 {
                                        c"foundation".as_ptr().cast_mut()
                                    } else {
                                        c"walls".as_ptr().cast_mut()
                                    },
                                    true,
                                ) as i32)
                                    != 0
                                && !hidden.contains(w))
                            {
                                (*s).section_solid = true;
                                scene_part(
                                    s,
                                    w,
                                    if (footing as i32) != 0 {
                                        c"foundation".as_ptr().cast_mut()
                                    } else {
                                        c"walls".as_ptr().cast_mut()
                                    },
                                );
                                (*s).cut_index += 1;
                                if !get((*s).opening_hosts, id(w)).is_null() {
                                    (*s).section_solid = false;
                                    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
                                    {
                                        let mut k: i32 = 0;
                                        while k < count(ops) {
                                            {
                                                let o: *mut Json = at(ops, k);
                                                if is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                                                    opening_model(
                                                        s,
                                                        o,
                                                        w,
                                                        base + num(o, c"sill".as_ptr().cast_mut()),
                                                    );
                                                }
                                            }
                                            k += 1;
                                        }
                                    }
                                } else {
                                    wall_model(
                                        s,
                                        joints.nearby(PlanRef::from_raw(w)),
                                        None,
                                        w,
                                        base,
                                        if i != 0 {
                                            num(l, c"floorThickness".as_ptr().cast_mut())
                                        } else {
                                            0.0f64
                                        },
                                        &rises[wall_run(&rises, w)],
                                    );
                                }
                                (*s).section_solid = false;
                            }
                        }
                        j += 1;
                    }
                }
                if !(*s).framing {
                    {
                        let mut j: i32 = 0;
                        while j < count(objects) {
                            {
                                let o: *mut Json = at(objects, j);
                                let layer: *mut i8 =
                                    text(definition((*s).lib, o), c"layer".as_ptr().cast_mut());
                                if (is(o, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                                    && (object_visible(
                                        p,
                                        o,
                                        if (*layer as i32) != 0 {
                                            layer
                                        } else {
                                            c"objects".as_ptr().cast_mut()
                                        },
                                        true,
                                    ) as i32)
                                        != 0
                                    && !hidden.hides(PlanRef::from_raw(o))
                                {
                                    scene_part(
                                        s,
                                        o,
                                        if (*layer as i32) != 0 {
                                            layer
                                        } else {
                                            c"objects".as_ptr().cast_mut()
                                        },
                                    );
                                    object_model(
                                        s,
                                        o,
                                        base + room_offset(p, l, &raw mut f, xy(o))
                                            + num(o, c"elevation".as_ptr().cast_mut()),
                                    );
                                }
                            }
                            j += 1;
                        }
                    }
                }
                if !(*s).framing {
                    scene_part(s, null_mut::<Json>(), c"cabinets".as_ptr().cast_mut());
                    // SAFETY: the drawing, level and callbacks stay bound for this pass.
                    let mut kitchen = unsafe { SceneOutput::bind(s, null_mut()) };
                    let lookup = unsafe { SurfaceLookup::active((*s).plan) };
                    draw_kitchen(&mut kitchen, lookup, unsafe { PlanRef::from_raw(l) });
                    scene_part(s, null_mut::<Json>(), c"fireplaces".as_ptr().cast_mut());
                    chimney_model(s);
                }
                extras(s, l, &raw mut f);
                free_faces(&raw mut f);
                (*s).faces = null_mut::<Faces>();
                (*s).section_solid = true;
                scene_part(s, null_mut::<Json>(), c"roof".as_ptr().cast_mut());
                roof_trim(s, l);
                (*s).section_solid = false;
            }
            i += 1;
        }
    }
    std::mem::drop(geometry);
    (*s).level = null_mut::<Json>();
    if ((*s).framing as i32) != 0 || (visible(p, c"framing".as_ptr().cast_mut(), true) as i32) != 0
    {
        framing_model(s);
    }
}

#[no_mangle]
pub unsafe extern "C" fn solid_loop(
    s: *mut Scene,
    pts: *mut Json,
    lo: f64,
    hi: f64,
    rgb: u32,
    holes: *mut Json,
) {
    let n: i32 = count(pts);
    if n < 3 || n > 8192 || hi <= lo {
        return;
    }
    let q = ring_vec(PlanRef::from_raw(pts));
    surface(s, &q, hi, hi - lo, null_mut::<Json>(), rgb, holes);
}

#[no_mangle]
pub unsafe extern "C" fn bar_model(
    s: *mut Scene,
    a: V,
    b: V,
    width: f64,
    lo: f64,
    hi: f64,
    rgb: u32,
) {
    if width > 0.0001f64 && dist(a, b) > 0.0001f64 {
        beam(s, a, b, width, lo, hi, rgb);
    }
}

/// # Safety
/// Same contract as [`tri`]; `corners` must point to four points.
#[no_mangle]
pub unsafe extern "C" fn model_block(
    s: *mut Scene,
    corners: *mut V,
    bottom: f64,
    top: f64,
    rgb: u32,
) {
    // SAFETY: guaranteed by the caller; the corners are copied before any
    // callback runs.
    block(s, unsafe { corners4(corners) }, bottom, top, rgb, rgb);
}

#[no_mangle]
pub unsafe extern "C" fn model_quad(s: *mut Scene, a: V3, b: V3, c: V3, d: V3, rgb: u32) {
    quad(s, a, b, c, d, rgb);
}

/// Triangles of a cone or cylinder from `a` to `b`, side by side around
/// the axis. An end with almost no radius gets no triangles of its own.
fn cylinder_triangles(a: V3, b: V3, axis: V3, ra: f64, rb: f64, sides: i32) -> Vec<[V3; 3]> {
    let up = if fabs(axis.y) < 0.8 {
        V3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        }
    } else {
        V3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        }
    };
    let u = normalized(normal3(axis, up));
    let w = normal3(axis, u);
    let mut x = plus(a, times(u, ra));
    let mut y = plus(b, times(u, rb));
    let mut out = Vec::with_capacity(4 * usize::try_from(sides).unwrap_or(0));
    for i in 1..=sides {
        let t = (2.0 * std::f64::consts::PI * f64::from(i)) / f64::from(sides);
        let dir = plus(times(u, cos(t)), times(w, sin(t)));
        let p0 = plus(a, times(dir, ra));
        let p1 = plus(b, times(dir, rb));
        if ra > 1e-06 {
            out.push([a, p0, x]);
            out.push([x, p0, p1]);
        }
        if rb > 1e-06 {
            out.push([b, y, p1]);
            out.push([p1, y, x]);
        }
        x = p0;
        y = p1;
    }
    out
}

/// # Safety
/// The active scene has a readable drawing, live triangle sink and
/// writable section counter for this synchronous geometry pass.
#[no_mangle]
pub unsafe extern "C" fn cylinder_model(
    s: *mut Scene,
    a: V3,
    b: V3,
    ra: f64,
    rb: f64,
    sides: i32,
    rgb: u32,
) {
    if !s.is_null() {
        unsafe { SceneOutput::bind(s, null_mut()) }.cylinder([a, b], [ra, rb], sides, rgb);
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;

    #[test]
    fn sheet_cuts_keep_indices_and_reject_the_whole_overfilled_profile() {
        let sheet = footprint_points(v(0., 0.), 0., 20., 20.);
        let empty: [V; 0] = [];
        let outside = footprint_points(v(30., 0.), 0., 4., 4.);
        let inside = footprint_points(v(0., 0.), 0., 10., 10.);
        let mut profile = SheetProfile::new(&sheet);
        profile.cut(&empty);
        profile.cut(&outside);
        profile.cut(&inside);
        assert_eq!(profile.count, 3);
        assert_eq!(profile.cuts.len(), 1);
        assert_eq!(profile.cuts[0].0, 3);
        assert_eq!(profile.area(), 300.);
        let oversized = vec![v(0., 0.); 2037];
        profile.cut(&oversized);
        assert_eq!(profile.area(), 400.);
    }

    #[test]
    fn saved_cuts_are_private_after_reading() {
        let points = footprint_points(v(0., 0.), 0., 10., 10.);
        let cut = owned_ring(footprint_points(v(0., 0.), 0., 2., 4.));
        let shape = SheetProfile::new(&points).openings(std::iter::once(cut.view()));
        std::mem::drop(cut);
        assert!((shape.area() - 92.).abs() < 1e-12);
    }

    #[test]
    fn colors_require_complete_hex_components() {
        assert_eq!(parse_color(b"#aB3", true), Some(0xaabb33));
        assert_eq!(parse_color(b"#aB3", false), None);
        assert_eq!(parse_color(b"#Ff0010", false), Some(0xff0010));
        assert_eq!(parse_color(b"#11223z", true), None);
        assert_eq!(parse_color(b"#1122334", true), None);
    }

    #[test]
    fn mirrored_catalog_faces_and_invalid_indices() {
        let v = catalog_vertices(
            &[0, 0, 0, 2, -3, 4, 5, 0, 1],
            v(1.0, 2.0),
            0.0,
            3.0,
            0.5,
            [2.0, 3.0, 4.0],
        );
        let ([a, b, c], slot) = catalog_face(&[0, 1, 2, -1], &v, true).unwrap();
        assert_eq!(
            (a.x, b.x, c.x, c.y, c.z, slot),
            (1.0, 6.0, 3.0, -3.0, 8.0, 65535)
        );
        assert!(catalog_face(&[0, 1, -1, 0], &v, false).is_none());
        assert!(catalog_face(&[0, 1, 2], &v, false).is_none());
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    const SQUARE: [V; 4] = [
        V { x: 0.0, y: 0.0 },
        V { x: 10.0, y: 0.0 },
        V { x: 10.0, y: 6.0 },
        V { x: 0.0, y: 6.0 },
    ];

    fn rise(wall: usize, a: f64, b: f64, start: f64, end: f64, rule: i32) -> Rise {
        Rise {
            wall: wall as *mut Json,
            a,
            b,
            start,
            end,
            rule,
        }
    }

    fn xyzs<const N: usize>(q: [V3; N]) -> [(f64, f64, f64); N] {
        q.map(|p| (p.x, p.y, p.z))
    }

    #[test]
    fn filtered_solids_keep_outer_section_and_count_only_live_cuts() {
        let mut scene = Scene {
            section_solid: false,
            cut_index: 6,
            ..Default::default()
        };
        // SAFETY: the filters consume every face here, without a native sink.
        let mut out = unsafe { SceneOutput::local(&mut scene, null_mut()) };
        let ring = [v(0., 0.), v(2., 0.), v(2., 2.), v(0., 2.)];
        let mut triangles = 0;
        out.in_section(true, |s| {
            s.in_section(false, |s| {
                s.block_triangles(ring, 0., 1., 5, |_, _, _| triangles += 1)
            });
            s.sheet_triangles(&SheetProfile::new(&ring), 1., 1., 5, |_, _, _| {
                triangles += 1
            });
            s.block_triangles(ring, 0., 1., 5, |_, _, _| triangles += 1);
        });
        assert_eq!(triangles, 36);
        assert_eq!(scene.cut_index, 9);
        assert!(!scene.section_solid);
    }

    #[test]
    fn temporary_layout_cannot_become_a_stored_material_owner() {
        let plan = json::Owned::from_bytes(br#"{"objects":[{"id":"cab"}]}"#).unwrap();
        let draft = plan.view().duplicate().unwrap();
        let mut scene = Scene {
            plan: plan.view().as_ptr().cast_mut(),
            ..Default::default()
        };
        // SAFETY: plan and scene are live, and no native sink is called.
        let mut out = unsafe { SceneOutput::local(&mut scene, null_mut()) };
        assert!(out
            .for_item(c"objects", draft.view().field(c"objects").at(0))
            .owner()
            .is_null());
        assert_eq!(
            out.for_item(c"objects", plan.view().field(c"objects").at(0))
                .owner()
                .id(),
            c"cab"
        );
    }

    #[test]
    fn room_scopes_restore_the_scene_after_nested_exit() {
        let mut faces = Faces::default();
        let mut scene = Scene {
            room: 5,
            faces: &mut faces,
            ..Default::default()
        };
        // SAFETY: no callback is made. Both records stay in this scope.
        let mut output = unsafe { SceneOutput::local(&mut scene, null_mut()) };
        let value = output.with_room_at(V::default(), |out| {
            out.with_room_at(V::default(), |_| None::<i32>)
        });
        assert!(value.is_none());
        assert_eq!(scene.room, 5);
    }

    #[test]
    fn temporary_scene_resources_restore_existing_slots_on_early_return() {
        let mut saved = Chimney::default();
        let mut scene = Scene {
            stacks: &raw mut saved,
            nstacks: 1,
            framing: true,
            ..Default::default()
        };
        let ptr = std::ptr::NonNull::from(&mut scene);
        let enter = || {
            // SAFETY: the outer frame and its record stay fixed until both
            // guards drop. Framing needs neither terrain nor catalog input.
            let outer = unsafe { SceneGeometry::bind(ptr, true) };
            assert!(unsafe { (*ptr.as_ptr()).stacks.is_null() });
            let inner = unsafe { SceneGeometry::bind(ptr, true) };
            assert_eq!(unsafe { (*inner.as_ptr()).nstacks }, 0);
            std::mem::drop(inner);
            assert_eq!(unsafe { (*outer.as_ptr()).nstacks }, 0);
        };
        enter();
        assert_eq!(scene.stacks, &raw mut saved);
        assert_eq!(scene.nstacks, 1);
        assert!(scene.ground.is_null());
    }

    #[test]
    fn views_refuse_bad_counts_and_null() {
        let q = SQUARE;
        // SAFETY: the pointer covers four points and bad inputs are not read.
        unsafe {
            assert_eq!(view(q.as_ptr(), 4).len(), 4);
            assert!(view(q.as_ptr(), 0).is_empty());
            assert!(view(q.as_ptr(), -3).is_empty());
            assert!(view(null_mut::<V>(), 4).is_empty());
            assert!(face_edges(null_mut()).is_empty());
            assert!(face_rooms(null_mut()).is_empty());
        }
        assert_eq!(ring_prefix(&q, 9).len(), 4);
        assert!(side_stretch(&[], 0).is_none());
        assert!(side_stretch(&[], -8).is_none());
        assert!(side_stretch(
            &[Stretch {
                a: V::default(),
                b: v(1., 0.),
                wall: null_mut(),
                left: -1,
                right: -1
            }],
            -1
        )
        .is_none());
    }

    #[test]
    fn exported_copies_round_trip() {
        // SAFETY: the copy is owned by the guard and freed once.
        unsafe {
            assert!(crt_copy_with_capacity::<f64>(&[], 64).is_null());
            let copy = NativeArray::new(crt_copy_with_capacity(&[1.0, 2.0, 3.0], 64), 3);
            assert_eq!(copy.as_slice(), [1.0, 2.0, 3.0]);
        }
    }

    #[test]
    fn finish_cuts_follow_the_wall_slope() {
        let span = Range1 { lo: 0.0, hi: 10.0 };
        let (cuts, n) = finish_cuts(span, 0.0, 10.0, -1.0, 2.0, 6.0);
        assert_eq!(cuts[..n], [0.0, 4.0, 8.0, 10.0]);
        let (cuts, n) = finish_cuts(span, 0.0, 10.0, 0.0, 2.0, 6.0);
        assert_eq!(cuts[..n], [0.0, 10.0]);
        let (cuts, n) = finish_cuts(span, 0.0, 0.0, 1.0, -5.0, 3.0);
        assert_eq!(cuts[..n], [0.0, 3.0, 10.0]);
    }

    #[test]
    fn finish_panel_flips_only_its_front() {
        let panel = |right| {
            finish_panel(
                v(0.0, 0.0),
                v(4.0, 0.0),
                v(0.0, 2.0),
                v(0.0, 1.0),
                3.0,
                [5.0, 6.0],
                right,
            )
            .map(xyzs)
        };
        let (left, right) = (panel(false), panel(true));
        assert_eq!(left[0][0], (0.0, 3.0, 2.0));
        assert_eq!(left[0][2], (4.0, 6.0, 2.0));
        assert_eq!(right[0][0], left[0][1]);
        assert_eq!(left[1..], right[1..]);
    }

    #[test]
    fn wall_runs_and_heights() {
        let mut rises = vec![
            rise(32, 0.0, 10.0, 80.0, 90.0, 1),
            rise(16, 5.0, 10.0, 120.0, 120.0, 0),
            rise(16, 0.0, 5.0, 100.0, 110.0, 0),
        ];
        rises.sort_by(rise_order);
        let run = wall_run(&rises, 16 as *mut Json);
        assert_eq!(run, 0..2);
        assert!(wall_run(&rises, 24 as *mut Json).is_empty());
        let own = &rises[run];
        assert_eq!(profile_top(96.0, own, 2.5, 2.5), 105.0);
        assert_eq!(profile_top(96.0, own, 7.0, 7.0), 120.0);
        assert_eq!(profile_top(96.0, &[], 7.0, 7.0), 96.0);
        // A plain roof never lowers the wall. A cutting one does, to a foot.
        assert_eq!(profile_top(96.0, &rises[2..], 5.0, 5.0), 96.0);
        let cut = [rise(16, 0.0, 10.0, 0.0, 80.0, 2)];
        assert_eq!(profile_top(96.0, &cut, 5.0, 5.0), 40.0);
        assert_eq!(profile_top(96.0, &cut, 0.0, 0.0), 12.0);
    }

    #[test]
    fn native_profiles_match_the_safe_run() {
        let mut rises = [
            rise(16, 0.0, 5.0, 100.0, 110.0, 0),
            rise(32, 0.0, 10.0, 80.0, 90.0, 1),
        ];
        let all = Profiles {
            items: rises.as_mut_ptr(),
            n: 2,
            capacity: 2,
        };
        // SAFETY: the list is sorted and outlives both views.
        unsafe {
            let found = wall_profile(all, 32 as *mut Json);
            assert_eq!((found.n, found.capacity), (1, 0));
            assert_eq!(rise_slice(found)[0].start, 80.0);
            let none = wall_profile(all, 48 as *mut Json);
            assert!(none.items.is_null() && none.n == 0);
        }
    }

    #[test]
    fn tapered_beam_faces_keep_order_and_depth() {
        let faces = taper_faces(v(0.0, 0.0), v(8.0, 0.0), 5.0, 9.0, 2.0, 1.0, -3.0).map(xyzs);
        assert_eq!(
            faces[4],
            [
                (0.0, 5.0, 1.0),
                (0.0, 5.0, -1.0),
                (8.0, 9.0, -1.0),
                (8.0, 9.0, 1.0)
            ]
        );
        // A negative depth collapses that end instead of rising above it.
        assert_eq!(
            faces[5],
            [
                (8.0, 9.0, 1.0),
                (8.0, 9.0, -1.0),
                (0.0, 4.0, -1.0),
                (0.0, 4.0, 1.0)
            ]
        );
        assert_eq!(
            faces[0],
            [
                (0.0, 5.0, 1.0),
                (0.0, 5.0, -1.0),
                (0.0, 4.0, -1.0),
                (0.0, 4.0, 1.0)
            ]
        );
    }

    #[test]
    fn ring_extents_and_longest_side() {
        assert_eq!(axis_span(&SQUARE, v(1.0, 0.0)), (0.0, 10.0));
        assert_eq!(axis_span(&SQUARE, v(0.0, -1.0)), (-6.0, 0.0));
        assert_eq!(axis_span(&[], v(1.0, 0.0)), (0.0, 0.0));
        let axis = longest_side(&SQUARE);
        assert_eq!((axis.x, axis.y), (1.0, 0.0));
        let axis = longest_side(&[]);
        assert_eq!((axis.x, axis.y), (1.0, 0.0));
        assert_eq!(side_holding(&SQUARE, v(10.0, 1.0), v(10.0, 5.0)), Some(1));
        assert_eq!(side_holding(&SQUARE, v(10.0, 1.0), v(5.0, 5.0)), None);
        assert_eq!(side_holding(&[], v(0.0, 0.0), v(1.0, 0.0)), None);
    }

    #[test]
    fn rings_overlap_by_corner_crossing_or_cover() {
        let label = v(5.0, 3.0);
        let moved = |x: f64, y: f64| SQUARE.map(|p| add(p, v(x, y)));
        assert!(rings_overlap(label, &SQUARE, &moved(8.0, 4.0)));
        assert!(!rings_overlap(label, &SQUARE, &moved(20.0, 0.0)));
        // Neither outline holds a corner of the other, only sides cross.
        let cross = [v(1.0, -2.0), v(2.0, -2.0), v(2.0, 8.0), v(1.0, 8.0)];
        assert!(rings_overlap(label, &SQUARE, &cross));
        let cover = [v(-5.0, -5.0), v(50.0, -5.0), v(50.0, 50.0), v(-5.0, 50.0)];
        assert!(rings_overlap(label, &SQUARE, &cover));
        assert!(!rings_overlap(label, &SQUARE, &SQUARE[..2]));
        assert!(!rings_overlap(label, &SQUARE, &[label; 2049]));
    }

    #[test]
    fn strips_return_from_sheared_space() {
        let at = |x: f64| Crossing {
            mid: x,
            x0: x,
            x1: x,
            ring: 0,
        };
        let q = strip_corners(at(0.0), at(4.0), 1.0, 2.0);
        for (p, y) in q.into_iter().zip([1.0, 1.0, 2.0, 2.0]) {
            assert!((shear(p) - y).abs() < 1e-12);
        }
        assert_eq!(q.map(|p| p.x), [0.0, 4.0, 4.0, 0.0]);
    }

    #[test]
    fn gutters_and_round_parts() {
        let round = gutter_section(true);
        assert_eq!(round.len(), 17);
        assert_eq!((round[0].x, round[0].y), (1.0, -1.25));
        let k_style = gutter_section(false);
        assert_eq!(k_style.len(), 11);
        assert_eq!((k_style[10].x, k_style[10].y), (5.25, -1.1));
        let ring = regular_polygon::<20>(v(1.0, 2.0), 8.0);
        assert_eq!((ring[0].x, ring[0].y), (9.0, 2.0));
        assert!(ring
            .iter()
            .all(|&p| (dist(p, v(1.0, 2.0)) - 8.0).abs() < 1e-12));
    }

    #[test]
    fn cones_skip_the_pointed_end() {
        let a = xyz(v(0.0, 0.0), 0.0);
        let b = xyz(v(0.0, 0.0), 5.0);
        let axis = xyz(v(0.0, 0.0), 1.0);
        assert_eq!(cylinder_triangles(a, b, axis, 2.0, 2.0, 12).len(), 48);
        let cone = cylinder_triangles(a, b, axis, 2.0, 0.0, 12);
        assert_eq!(cone.len(), 24);
        assert_eq!(xyzs(cone[0])[0], (0.0, 0.0, 0.0));
    }

    #[test]
    fn rim_faces_share_both_rings() {
        let a = SQUARE.map(|p| xyz(p, 0.0));
        let b = SQUARE.map(|p| xyz(p, 1.0));
        let faces = rim_faces(a, b).map(xyzs);
        assert!(faces[0].iter().all(|p| p.1 == 1.0));
        assert!(faces[1].iter().all(|p| p.1 == 0.0));
        assert_eq!(faces[2], xyzs([a[0], a[1], b[1], b[0]]));
        assert_eq!(faces[3], xyzs([a[3], b[3], b[2], a[2]]));
    }
}
