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

/// # Safety
/// `hex` is null or a terminated color name that stays readable for the call.
#[no_mangle]
pub unsafe extern "C" fn color(hex: *mut i8, fallback: u32) -> u32 {
    if hex.is_null() {
        return fallback;
    }
    // SAFETY: the name is terminated and not null.
    let name = unsafe { std::ffi::CStr::from_ptr(hex) };
    parse_color(name.to_bytes(), true).unwrap_or(fallback)
}

/// # Safety
/// `hex` is null or a terminated color name that stays readable for the call.
#[no_mangle]
pub unsafe extern "C" fn valid_color(hex: *mut i8) -> bool {
    // SAFETY: the name is terminated and not null.
    !hex.is_null()
        && parse_color(unsafe { std::ffi::CStr::from_ptr(hex) }.to_bytes(), false).is_some()
}

/// # Safety
/// The library data is null or readable, and `name` is null or a terminated
/// material name.
#[no_mangle]
pub unsafe extern "C" fn material(lib: Library, name: *mut i8, fallback: u32) -> u32 {
    if name.is_null() {
        return fallback;
    }
    // SAFETY: the caller keeps the library and the name readable.
    let (library, name) = unsafe { (PlanRef::from_raw(lib.data), std::ffi::CStr::from_ptr(name)) };
    let entry = library.field(c"materials").field(name);
    parse_color(entry.text(c"color").to_bytes(), true).unwrap_or(fallback)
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
    // SAFETY: both nodes are only read here, by the caller's contract.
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
/// `corners` is null or points to four writable, suitably aligned points.
#[no_mangle]
pub unsafe extern "C" fn footprint(p: V, angle: f64, w: f64, d: f64, corners: *mut V) {
    if corners.is_null() {
        return;
    }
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
    // SAFETY: both nodes are only read here, by the caller's contract.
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
    // SAFETY: the caller keeps the three nodes readable.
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

fn xyz(p: V, h: f64) -> V3 {
    V3 {
        x: p.x,
        y: h,
        z: p.y,
    }
}

/// The two triangles that make up quad `a b c d`, in emit order.
pub(crate) fn quad_triangles(a: V3, b: V3, c: V3, d: V3) -> [[V3; 3]; 2] {
    [[a, b, c], [c, d, a]]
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

/// Footprint of a beam of width `w` from `a` to `b`.
fn beam_points(a: V, b: V, w: f64) -> [V; 4] {
    footprint_points(
        mul(add(a, b), 0.5),
        atan2(b.y - a.y, b.x - a.x),
        dist(a, b),
        w,
    )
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

/// The wall stretch behind one room side. The low bit of `side` holds the
/// walking direction, the rest is the stretch index.
fn side_stretch(edges: &[Stretch], side: i32) -> Option<Stretch> {
    edges.get(usize::try_from(side).ok()? / 2).copied()
}

/// Corners of a regular polygon, counterclockwise from the X axis.
fn regular_polygon<const N: usize>(center: V, radius: f64) -> [V; N] {
    std::array::from_fn(|j| {
        let angle = (2.0 * std::f64::consts::PI * j as f64) / N as f64;
        add(center, rotate(v(radius, 0.0), angle))
    })
}

pub(crate) fn roof_elevation(r: PlanRef<'_>, p: V) -> f64 {
    r.num(c"baseHeight") + (r.num(c"pitch") / 12.) * dot(sub(p, r.point(c"baseA")), r.point(c"up"))
}

/// # Safety
/// The roof plane is null or readable during the calculation.
#[no_mangle]
pub unsafe extern "C" fn roof_z(r: *mut Json, p: V) -> f64 {
    // SAFETY: the plane is only read during this call.
    roof_elevation(unsafe { PlanRef::from_raw(r) }, p)
}

/// The node that holds the finishes of a roof plane. The planes of a dormer
/// share the ones of the dormer.
fn roof_owner<'a>(plan: PlanRef<'a>, roof: PlanRef<'a>) -> PlanRef<'a> {
    if roof.has(c"dormerId") {
        plan.field(c"dormers").find_id(roof.text(c"dormerId"))
    } else {
        roof
    }
}

/// Height of a sheet at `p`: on its roof plane, or else level at `top`.
fn sheet_height(roof: PlanRef<'_>, top: f64, p: V) -> f64 {
    if roof.is_null() {
        top
    } else {
        roof_elevation(roof, p)
    }
}

/// Whether the 3D view shows an item. `layer` holds the items of this
/// collection that have no layer of their own.
fn shown(
    plan: PlanRef<'_>,
    collection: &std::ffi::CStr,
    item: PlanRef<'_>,
    layer: &std::ffi::CStr,
) -> bool {
    item_visible(plan, collection, item, layer, true)
}

/// The drawing's own record for a detected room.
fn room_tag<'a>(plan: PlanRef<'a>, room: &Room) -> PlanRef<'a> {
    plan.field(c"roomTags").resolve_child(room.tag)
}

/// Room types of the supplied catalog. The loaded catalog tells what they
/// are used for when there is no other.
fn room_profiles(lookup: SurfaceLookup<'_>) -> RoomProfiles<'_> {
    let functions = if lookup.library.is_null() {
        lookup.loaded
    } else {
        lookup.library
    };
    RoomProfiles::new(lookup.library, functions, lookup.plan)
}

/// The finish slot of a wall face. A face that several rooms share has one
/// slot for each room.
fn wall_side_slot(
    plan: PlanRef<'_>,
    graph: FaceView<'_>,
    wall: PlanRef<'_>,
    left: bool,
    room: i32,
) -> [i8; 128] {
    let shared = several_rooms(graph.edges(), wall.as_ptr().cast_mut(), left);
    let name = shared.then(|| {
        graph
            .room(room)
            .map_or(c"outside", |found| room_tag(plan, found).id())
    });
    let mut slot = [0; 128];
    write_wall_side(&mut slot, left, name);
    slot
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

/// Faces of a slab: the side walls, then each triangle of the top together
/// with the one under it.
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

/// Draws a placed object: a cabinet, a shape of its own or a catalog mesh.
fn draw_object<'a>(s: &mut SceneSink<'a>, item: PlanRef<'a>, base: f64) {
    let lookup = s.active_lookup();
    if !cabinet_spec(lookup.library, item).is_null() {
        let unit = CabinetUnit::read(lookup, item);
        s.owned_by(item, |out| draw_casework(out, unit, base));
    } else if !s.fixture(item, base) {
        draw_catalog_item(s, item, PlanRef::empty(), base);
    }
}

/// # Safety
/// The scene is null or satisfies the [`scene_build`] contract. The item is
/// null or readable for as long as the scene's material book is in use.
#[no_mangle]
pub unsafe extern "C" fn object_model(s: *mut Scene, o: *mut Json, base: f64) {
    if let Some(scene) = std::ptr::NonNull::new(s) {
        // SAFETY: the caller keeps the scene and the item live.
        let (mut sink, item) = unsafe { (SceneSink::bind(scene), PlanRef::from_raw(o)) };
        draw_object(&mut sink, item, base);
    }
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
    /// immutable for the whole of `'a`.
    unsafe fn load<'a>(&self, library: &Library) -> Option<MeshWords<'a>> {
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
        // SAFETY: the same checked range, and the caller keeps the buffer
        // unchanged while this borrow is in use.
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
    /// Plants on the site follow the ground. `ground` finds its height.
    fn terrain_base(
        &self,
        level: PlanRef<'_>,
        ground: impl FnOnce(V) -> Option<f64>,
        base: f64,
    ) -> f64 {
        let plan = self.lookup.plan;
        if self.wall.is_null()
            && self.definition.is(c"layer", c"plants")
            && level.same_node(first_site_floor(plan))
            && self.item.field(c"props").option(c"followTerrain", true)
        {
            let grade = plan.settings().number(c"grade", site_grade(plan));
            return ground(self.item.xy()).unwrap_or(grade - 0.6) + self.item.num(c"elevation");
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

/// Draw an item from its catalog mesh, or fit it into `wall` when it has one.
fn draw_catalog_item<'a>(
    sink: &mut SceneSink<'a>,
    item: PlanRef<'a>,
    wall: PlanRef<'_>,
    base: f64,
) {
    let lookup = sink.lookup();
    let definition = catalog_definition(lookup.library, item);
    let variant = catalog_variant(definition, item);
    let object = CatalogObject {
        lookup,
        item,
        wall,
        definition,
        variant,
    };
    let base = object.terrain_base(sink.level(), |at| sink.landscape_height(at), base);
    if wall.is_null() && definition.has(c"plant") {
        // Plants keep their real placement, even behind a material proxy.
        sink.plant(item, definition, base);
        return;
    }
    let owner = sink.material_owner(item);
    let data = MeshSpan::read(variant.field(c"mesh")).map(|span| (sink.mesh_words(&span), span));
    sink.owned_by(owner, |out| match data {
        Some((data, span)) => {
            if let Some((positions, faces)) =
                data.as_ref().and_then(|data| span.split(data.as_slice()))
            {
                object.emit(out, base, positions, faces);
            }
        }
        None if wall.is_null() && definition.is_null() => {
            let points = footprint_points(
                item.xy(),
                item.num(c"rotation"),
                item.num(c"width"),
                item.num(c"depth"),
            );
            out.block(points, base, base + item.num(c"height"), 12168337);
        }
        None => {}
    });
}

/// # Safety
/// Use a live scene and matching callback context. Its catalog buffers,
/// drawing and terrain must remain readable across nested output. The
/// material owner (the proxy when present) outlives the material book.
#[no_mangle]
pub unsafe extern "C" fn catalog_mesh(s: *mut Scene, o: *mut Json, w: *mut Json, base: f64) {
    if let Some(scene) = std::ptr::NonNull::new(s) {
        // SAFETY: the caller keeps the scene, the item and the wall live.
        let (mut sink, item, wall) = unsafe {
            (
                SceneSink::bind(scene),
                PlanRef::from_raw(o),
                PlanRef::from_raw(w),
            )
        };
        draw_catalog_item(&mut sink, item, wall, base);
    }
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

/// Draws a wall piece whose top slopes from `high0` at corners 0 and 3 to
/// `high1` at corners 1 and 2.
fn wall_wedge(
    s: &mut SceneSink<'_>,
    q: [V; 4],
    low: f64,
    [high0, high1]: [f64; 2],
    [left, right]: [u32; 2],
) {
    let high0 = fmax(high0, low);
    let high1 = fmax(high1, low);
    if fabs(high0 - high1) < 1e-06 {
        s.block(q, low, high0, left, right);
    } else {
        s.prism(q, low, [high0, high1, high1, high0], left, right);
    }
}

/// Collects the visible area of one wall region instead of drawing it.
struct WallQuery<'q> {
    region: PlanRef<'q>,
    area: f64,
}

/// One wall, with the geometry around it that shapes its pieces.
#[derive(Clone, Copy)]
struct WallBody<'w, 'a> {
    wall: PlanRef<'a>,
    neighbors: WallSet<'w>,
    graph: FaceView<'w>,
    /// The ceilings and roofs that change the height of this wall.
    profile: &'w [Rise],
    base: f64,
}

impl WallBody<'_, '_> {
    fn half_width(&self) -> f64 {
        self.wall.num(c"thickness") * 0.5
    }

    fn identity(&self) -> *mut Json {
        self.wall.as_ptr().cast_mut()
    }

    /// Height of the wall at `x`, under the rises that span `region`.
    fn top(&self, x: f64, region: f64) -> f64 {
        wall_profile_height(self.wall, self.profile, x, region)
    }
}

/// A stretch of a wall from `a` to `b` along its length, limited to a band
/// between `low` and `high` above its base. The top may slope.
#[derive(Clone, Copy)]
struct WallPiece {
    corners: [V; 4],
    a: f64,
    b: f64,
    low: f64,
    high: f64,
    heights: [f64; 2],
    colors: [u32; 2],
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

/// The spans of a finish region that fall on one wall piece.
struct RegionBand {
    lo: f64,
    hi: f64,
    spans: Vec<Range1>,
}

impl RegionBand {
    fn new(
        plan: PlanRef<'_>,
        body: &WallBody<'_, '_>,
        piece: &WallPiece,
        region: PlanRef<'_>,
    ) -> Option<Self> {
        let (y0, y1) = (region.num(c"y0"), region.num(c"y1"));
        let full = region.flag(c"full");
        let lo = fmax(piece.low, if full { 0. } else { fmin(y0, y1) });
        let hi = fmin(piece.high, if full { piece.high } else { fmax(y0, y1) });
        if hi <= lo {
            return None;
        }
        let spans = region_ranges(plan.field(c"walls"), body.wall, region, &piece.corners);
        (!spans.is_empty()).then_some(Self { lo, hi, spans })
    }

    /// Visit each visible panel with its two ends along the wall, its bottom
    /// and the height of its top at both ends.
    fn visit(&self, base: f64, piece: &WallPiece, mut panel: impl FnMut([f64; 2], f64, [f64; 2])) {
        let &WallPiece { a, b, .. } = piece;
        let [height0, height1] = piece.heights;
        let slope = (height1 - height0) / (b - a);
        let z = base + self.lo;
        for &span in &self.spans {
            let (cuts, used) = finish_cuts(span, a, height0, slope, self.lo, self.hi);
            for pair in cuts[..used].windows(2) {
                let (x, y) = (pair[0], pair[1]);
                let tops = [x, y].map(|t| {
                    base + clamp(height0 + slope * (clamp(t, a, b) - a), self.lo, self.hi)
                });
                if fmax(tops[0], tops[1]) <= z + 0.001 || y - x < 0.001 {
                    continue;
                }
                panel([x, y], z, tops);
            }
        }
    }
}

/// Draws the body of a wall piece, with its lower section and cap when it
/// has them. Returns the offsets of the finished faces from the wall line.
fn wall_layers<'a>(s: &mut SceneSink<'a>, body: &WallBody<'_, 'a>, piece: &WallPiece) -> [f64; 2] {
    let &WallBody {
        wall,
        neighbors,
        base,
        ..
    } = body;
    let &WallPiece { a, b, low, .. } = piece;
    let plan = s.plan();
    let width = wall.num(c"thickness");
    let mut faces = [width * 0.5, (-width) * 0.5];
    let sill = sill_depth_for(plan, wall);
    let [h0, h1] = piece.heights.map(|h| base + fmin(piece.high, h - sill));
    let bottom = base + low;
    let mut upper = bottom;
    let pony = wall.field(c"pony");
    if !pony.is_null() && pony.num(c"height") > low {
        let top = base + pony.num(c"height");
        let lower = wall_range(plan, wall, WALL_LOWER);
        faces = [lower.hi, lower.lo];
        let corners = section_shape(plan, neighbors, wall, WALL_LOWER, a, b);
        let mut fallback = [11964541, 15131095];
        if wall.flag(c"reverseLayers") {
            fallback.reverse();
        }
        let left = s.finish(wall, c"lower-left", fallback[0]);
        let right = s.finish(wall, c"lower-right", fallback[1]);
        let tops = [fmin(h0, top), fmin(h1, top)];
        wall_wedge(s, corners, bottom, tops, [left, right]);
        if pony.flag(c"cap") && fmin(h0, h1) > top {
            let corners = section_shape(plan, neighbors, wall, WALL_CAP, a, b);
            let cap = s.finish(wall, c"cap", 13551023);
            let high = fmin(top + 1.5, fmin(h0, h1));
            s.block(corners, top, high, cap, cap);
        }
        upper = top;
    }
    s.with_glass_walls(wall.is(c"typeId", c"glass-wall"), |s| {
        wall_wedge(s, piece.corners, upper, [h0, h1], piece.colors);
    });
    faces
}

/// Draws the finish panels that cover parts of one wall piece.
fn wall_panels<'a>(
    s: &mut SceneSink<'a>,
    body: &WallBody<'_, 'a>,
    piece: &WallPiece,
    [left, right]: [f64; 2],
) {
    let wall = body.wall;
    let half = body.half_width();
    let normal = perp(unit(wall.direction()));
    let plan = s.plan();
    for region in plan.field(c"wallRegions").children() {
        if !region.is(c"wallId", wall.id()) || !shown(plan, c"wallRegions", region, c"wall-regions")
        {
            continue;
        }
        let Some(band) = RegionBand::new(plan, body, piece, region) else {
            continue;
        };
        let rgb = s.surface(region, c"face", c"stone-ledgestone", 11377024);
        let on_right = region.is(c"side", c"right");
        let offset = if on_right {
            fmin(right, -half)
        } else {
            fmax(left, half)
        };
        let back = mul(normal, offset);
        let front = add(back, mul(normal, if on_right { -0.25 } else { 0.25 }));
        band.visit(body.base, piece, |ends, z, tops| {
            let [u, w] = ends.map(|x| wall.along(x));
            for [p0, p1, p2, p3] in finish_panel(u, w, front, back, z, tops, on_right) {
                s.quad(p0, p1, p2, p3, rgb);
            }
        });
    }
}

fn wall_piece<'a>(
    s: &mut SceneSink<'a>,
    body: &WallBody<'_, 'a>,
    piece: &WallPiece,
    query: Option<&mut WallQuery<'_>>,
) {
    if piece.b <= piece.a || piece.high <= piece.low {
        return;
    }
    if let Some(query) = query {
        if let Some(band) = RegionBand::new(s.plan(), body, piece, query.region) {
            band.visit(body.base, piece, |[x, y], z, tops| {
                query.area += (y - x) * ((tops[0] - z) + (tops[1] - z)) * 0.5;
            });
        }
        return;
    }
    let faces = wall_layers(s, body, piece);
    wall_panels(s, body, piece, faces);
}

/// Most rises one level may collect.
const RISE_LIMIT: usize = 65536;

/// The wall is kept as an identity only. Rule 0 is a ceiling, which only
/// counts where it raises the wall. Other rules are roofs.
fn add_profile(
    all: &mut Vec<Rise>,
    wall: PlanRef<'_>,
    [a, b]: [f64; 2],
    [za, zb]: [f64; 2],
    rule: i32,
) {
    if b < a {
        add_profile(all, wall, [b, a], [zb, za], rule);
        return;
    }
    if b - a < 1e-06
        || (rule == 0
            && za <= wall_height_at(wall, a) + 0.0001
            && zb <= wall_height_at(wall, b) + 0.0001)
        || all.len() >= RISE_LIMIT
    {
        return;
    }
    all.push(Rise {
        wall: wall.as_ptr().cast_mut(),
        a,
        b,
        start: za,
        end: zb,
        rule,
    });
}

/// Whether a wall stays at its own height under a roof above it.
fn roof_skips_wall(wall: PlanRef<'_>) -> bool {
    wall.is_null()
        || wall.has(c"heightB")
        || matches!(
            wall.text(c"kind").to_bytes(),
            b"foundation" | b"divider" | b"railing" | b"deck-railing"
        )
}

/// A plane of the main roof, rather than one of a dormer or a return.
fn main_roof_plane(plane: PlanRef<'_>, level: PlanRef<'_>) -> bool {
    plane.is(c"levelId", level.id()) && !plane.has(c"dormerId") && !plane.has(c"returnOf")
}

/// Collects the roof heights over the outside walls of one level, and over
/// any other wall that asks to follow the roof.
fn roof_profiles(plan: PlanRef<'_>, index: i32, graph: FaceView<'_>, rises: &mut Vec<Rise>) {
    let planes = plan.field(c"roofPlanes");
    if planes.count() == 0 {
        return;
    }
    let levels = plan.field(c"levels");
    let level = levels.at(index);
    let own = planes.children().any(|r| main_roof_plane(r, level));
    let roof_level = if own { level } else { levels.at(index - 1) };
    if roof_level.is_null() {
        return;
    }
    let walls = plan.field(c"walls");
    for e in graph.edges() {
        let wall = walls.resolve_child(e.wall);
        let options = wall.field(c"roof");
        let exterior = (e.left < 0) != (e.right < 0);
        let knee = options.flag(c"knee");
        let lower = || wall.num(c"height") < level.num(c"height") - 1.;
        if roof_skips_wall(wall) || (!knee && (!own || !exterior || lower())) {
            continue;
        }
        let u = unit(wall.direction());
        let a = wall.point(c"a");
        let normal = mul(perp(u), wall.num(c"thickness") * 0.5);
        let xa = dot(sub(e.a, a), u);
        let xb = dot(sub(e.b, a), u);
        let (lo, hi) = (fmin(xa, xb), fmax(xa, xb));
        let start = rises.len();
        let mut cut = knee || options.flag(c"extendDown");
        for plane in planes
            .children()
            .filter(|&r| main_roof_plane(r, roof_level))
        {
            cut |= plane
                .field(c"clipWalls")
                .children()
                .any(|id| id.as_text() == wall.id());
            let base = level.num(c"elevation") + plane.num(c"thickness");
            for side in [-1., 1.] {
                let origin = add(a, mul(normal, side));
                for span in ring_intervals(plane.field(c"outline"), origin, u, lo, hi, 256) {
                    let ends = [span.lo, span.hi];
                    let heights =
                        ends.map(|x| roof_elevation(plane, add(origin, mul(u, x))) - base);
                    add_profile(rises, wall, ends, heights, 1);
                }
            }
        }
        if cut {
            for rise in &mut rises[start..] {
                rise.rule = 2;
            }
        }
    }
}

fn rise_at(r: Rise, x: f64) -> f64 {
    r.start + ((r.end - r.start) * (x - r.a)) / (r.b - r.a)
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
/// The wall is an identity, and its address is never followed.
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
    let rises = unsafe { rise_slice(all) };
    let run = &rises[wall_run(rises, w)];
    Profiles {
        items: if run.is_empty() {
            null_mut()
        } else {
            run.as_ptr().cast_mut()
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

/// Sorted positions from `a` to `b` where the top or the finish of a wall
/// changes. `sections` adds the ends of every room along the wall.
fn profile_cuts(body: &WallBody<'_, '_>, a: f64, b: f64, sections: bool) -> Vec<f64> {
    let wall = body.wall;
    let profile = body.profile;
    let edges = body.graph.edges();
    let capacity = profile.len() * 4 + 2 + if sections { edges.len() * 2 } else { 0 };
    let mut cuts: Vec<f64> = Vec::with_capacity(capacity);
    cuts.extend([a, b]);
    if sections {
        let dir = unit(wall.direction());
        let start = wall.point(c"a");
        for e in edges.iter().filter(|e| e.wall == body.identity()) {
            for p in [e.a, e.b] {
                let t = dot(sub(p, start), dir);
                if t > a && t < b {
                    cuts.push(t);
                }
            }
        }
    }
    let own = Rise {
        wall: body.identity(),
        a,
        b,
        start: wall_height_at(wall, a),
        end: wall_height_at(wall, b),
        rule: 0,
    };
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
        // Keep room for the ends of every rise that is still to come.
        let room = capacity - 2 * (profile.len() - i);
        for &t in std::iter::once(&own).chain(profile[..i].iter().rev()) {
            if cuts.len() >= room {
                break;
            }
            let x = fmax(a, fmax(r.a, t.a));
            let y = fmin(b, fmin(r.b, t.b));
            if y <= x {
                continue;
            }
            let dx = rise_at(r, x) - rise_at(t, x);
            let dy = rise_at(r, y) - rise_at(t, y);
            if dx * dy < 0.0 {
                cuts.push(x + (dx * (y - x)) / (dx - dy));
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts
}

/// Draws one stretch of a wall up to its ceilings and roof, or measures a
/// region on it. The heights in `piece` come from the wall itself.
fn profiled_wall<'a>(
    s: &mut SceneSink<'a>,
    body: &WallBody<'_, 'a>,
    piece: WallPiece,
    mut query: Option<&mut WallQuery<'_>>,
) {
    let WallPiece { a, b, .. } = piece;
    if b - a < 1e-06 || piece.high <= piece.low {
        return;
    }
    let wall = body.wall;
    let edges = body.graph.edges();
    let sections = [true, false]
        .iter()
        .any(|&left| several_rooms(edges, body.identity(), left));
    if body.profile.is_empty() && !sections {
        let heights = [a, b].map(|x| wall_height_at(wall, x));
        wall_piece(s, body, &WallPiece { heights, ..piece }, query);
        return;
    }
    let side = mul(perp(unit(wall.direction())), body.half_width());
    let ends = piece.corners;
    let fallback = if wall.is(c"kind", c"foundation") {
        11184294
    } else {
        16052454
    };
    for span in profile_cuts(body, a, b, sections).windows(2) {
        let (x, y) = (span[0], span[1]);
        let mid = (x + y) * 0.5;
        if y - x < 1e-06 {
            continue;
        }
        let heights = [body.top(x, mid), body.top(y, mid)];
        let start = wall.along(x);
        let end = wall.along(y);
        let corners = [
            if x == a { ends[0] } else { add(start, side) },
            if y == b { ends[1] } else { add(end, side) },
            if y == b { ends[2] } else { sub(end, side) },
            if x == a { ends[3] } else { sub(start, side) },
        ];
        let colors = if sections && query.is_none() {
            [true, false].map(|left| {
                let room = nearest_room(edges, body.identity(), left, wall.along(mid));
                s.wall_finish(wall, body.graph, left, room, fallback)
            })
        } else {
            piece.colors
        };
        let part = WallPiece {
            corners,
            a: x,
            b: y,
            heights,
            colors,
            ..piece
        };
        wall_piece(s, body, &part, query.as_deref_mut());
    }
}

/// The one place where geometry meets the native scene. [`SceneSink`] and
/// [`SceneOutput`] are bound once, under a documented contract, and then
/// let the rest of the model code stay in safe Rust.
///
/// No method keeps a Rust reference to the scene while a callback or a
/// native model pass runs, since either may reach the scene through its
/// user context. Header fields are copied out or written back instead.
mod output {
    use super::*;
    use std::ffi::CStr;
    use std::marker::PhantomData;
    use std::ptr::NonNull;

    /// The native scene borrows these records only during synchronous model
    /// generation. Drop restores the caller's slots before releasing storage.
    struct SceneGeometry {
        // A callback can reach this same scene through its user context.
        // Never hold a Rust reference to the scene across that callback.
        scene: NonNull<Scene>,
        stacks: Vec<Chimney>,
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
        unsafe fn bind(mut ptr: NonNull<Scene>, terrain: bool) -> Self {
            // SAFETY: only borrow the scene to install the owned geometry.
            let scene = unsafe { ptr.as_mut() };
            // SAFETY: the caller keeps the drawing readable for this pass.
            let mut stacks = unsafe { scene_chimneys(scene) };
            let owned_ground = if terrain && scene.ground.is_null() && !scene.framing {
                // SAFETY: the caller grants terrain access on this thread.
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
                stacks,
                previous,
                owned_ground,
            }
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

    /// Puts one field of the scene header back when a scope ends, also after
    /// an early return.
    struct Restore<T: Copy + 'static> {
        scene: NonNull<Scene>,
        field: fn(&mut Scene) -> &mut T,
        previous: T,
    }

    impl<T: Copy> Drop for Restore<T> {
        fn drop(&mut self) {
            // SAFETY: only a bound sink makes this guard, and the guard never
            // leaves the sink method that made it. No callback is active.
            *(self.field)(unsafe { self.scene.as_mut() }) = self.previous;
        }
    }

    /// Exclusive, synchronous drawing access to one native scene.
    ///
    /// The material book can keep the owner of a finish after drawing, so
    /// every owner must live for `'a`, the lifetime of the drawing itself.
    /// The lifetime is invariant, which keeps the compiler from shortening
    /// it to accept a node of some temporary tree.
    pub(super) struct SceneSink<'a> {
        scene: NonNull<Scene>,
        plan: PlanRef<'a>,
        framing: bool,
        /// Set while glass panes are drawn. Panes use the glass sink and are
        /// never counted as solids for section cuts.
        glazing: bool,
        owners: PhantomData<fn(PlanRef<'a>) -> PlanRef<'a>>,
    }

    impl<'a> SceneSink<'a> {
        /// # Safety
        /// The scene, its drawing, libraries, level, book and terrain satisfy
        /// the [`scene_build`] contract until the sink is dropped, and `'a`
        /// does not outlive the drawing or the libraries. The book, when
        /// there is one, is not used after the drawing is released. Both
        /// triangle sinks and the part callback accept the scene's `user`
        /// context. Callbacks run on this thread. They may read the scene or
        /// draw another one, but never free or edit the drawing, the header
        /// or any geometry that the header points to.
        pub(super) unsafe fn bind(scene: NonNull<Scene>) -> Self {
            // SAFETY: the header is live and no reference to it remains.
            let (plan, framing) = unsafe {
                let header = scene.as_ref();
                (PlanRef::from_raw(header.plan), header.framing)
            };
            Self {
                scene,
                plan,
                framing,
                glazing: false,
                owners: PhantomData,
            }
        }

        /// Copy something out of the header. Readers are short closures in
        /// this module and never start a callback.
        fn header<R>(&self, read: impl FnOnce(&Scene) -> R) -> R {
            // SAFETY: bind keeps the header live, and the reference ends
            // before any callback can run.
            read(unsafe { self.scene.as_ref() })
        }

        /// Update the header between callbacks, as with [`Self::header`].
        fn edit<R>(&mut self, write: impl FnOnce(&mut Scene) -> R) -> R {
            // SAFETY: bind grants exclusive access between callbacks, and
            // the reference ends before the next one can run.
            write(unsafe { self.scene.as_mut() })
        }

        /// Change a header field until the returned guard drops.
        fn hold<T: Copy>(&mut self, field: fn(&mut Scene) -> &mut T, value: T) -> Restore<T> {
            Restore {
                scene: self.scene,
                field,
                previous: self.edit(|scene| std::mem::replace(field(scene), value)),
            }
        }

        pub(super) fn plan(&self) -> PlanRef<'a> {
            self.plan
        }

        pub(super) fn framing(&self) -> bool {
            self.framing
        }

        pub(super) fn level(&self) -> PlanRef<'a> {
            // SAFETY: the level belongs to the drawing, or is null.
            unsafe { PlanRef::from_raw(self.header(|scene| scene.level)) }
        }

        /// The highest level to draw. It is null when there is no limit.
        pub(super) fn top_level(&self) -> PlanRef<'a> {
            // SAFETY: the caller's level belongs to the drawing, or is null.
            unsafe { PlanRef::from_raw(self.header(|scene| scene.top_level)) }
        }

        /// The identifier of the only level to draw, if there is one.
        pub(super) fn only_level(&self) -> Option<&'a CStr> {
            let name = self.header(|scene| scene.only_level);
            // SAFETY: a non-null filter is terminated and outlives the pass.
            (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) })
        }

        /// The identifier of the level where a floor plan cuts the model.
        pub(super) fn cut_floor(&self) -> Option<&'a CStr> {
            let name = self.header(|scene| scene.cut_floor);
            // SAFETY: a non-null filter is terminated and outlives the pass.
            (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) })
        }

        /// Walls that show only their openings, keyed by wall identifier.
        pub(super) fn opening_hosts(&self) -> PlanRef<'a> {
            // SAFETY: the optional map stays readable for the whole pass.
            unsafe { PlanRef::from_raw(self.header(|scene| scene.opening_hosts)) }
        }

        /// The camera position when walls that face it should be left out.
        pub(super) fn facing_camera(&self) -> Option<V> {
            self.header(|scene| scene.hide_facing.then_some(scene.camera))
        }

        pub(super) fn draws_ceilings(&self) -> bool {
            self.header(|scene| scene.ceilings)
        }

        pub(super) fn omits_roofs(&self) -> bool {
            self.header(|scene| scene.omit_roofs)
        }

        pub(super) fn set_omit_roofs(&mut self, omit: bool) {
            self.edit(|scene| scene.omit_roofs = omit);
        }

        pub(super) fn skips_terrain(&self) -> bool {
            self.header(|scene| scene.skip_terrain)
        }

        pub(super) fn library(&self) -> Library {
            self.header(|scene| scene.lib)
        }

        /// The node that owns the finishes of an item: its stand-in, when a
        /// temporary copy is drawn, or else the item itself.
        pub(super) fn material_owner(&self, item: PlanRef<'a>) -> PlanRef<'a> {
            // SAFETY: a stand-in belongs to the drawing, or is null.
            let proxy = unsafe { PlanRef::from_raw(self.header(|scene| scene.proxy)) };
            if proxy.is_null() {
                item
            } else {
                proxy
            }
        }

        /// The height of the landscaped ground, when this scene has one.
        pub(super) fn landscape_height(&self, at: V) -> Option<f64> {
            let ground = self.header(|scene| scene.ground);
            // SAFETY: the shared ground stays live for this pass, and the
            // view ends here, before any callback can run.
            let view = unsafe { TerrainView::read(ground.as_ref()?) }?;
            Some(view.landscape(at))
        }

        /// The vertices and faces of one catalog mesh.
        pub(super) fn mesh_words(&self, span: &MeshSpan) -> Option<MeshWords<'a>> {
            // SAFETY: bind keeps the model buffers of the library unchanged
            // for `'a`. Decoded stock meshes are shared by reference count.
            unsafe { span.load(&self.library()) }
        }

        /// The catalogs behind default materials and cabinet profiles.
        pub(super) fn lookup(&self) -> SurfaceLookup<'a> {
            let plan = self.plan.as_ptr().cast_mut();
            // SAFETY: bind keeps the drawing and both libraries readable.
            unsafe { SurfaceLookup::read(self.library(), plan) }
        }

        /// The catalogs of the active scene library, which cabinets use.
        pub(super) fn active_lookup(&self) -> SurfaceLookup<'a> {
            // SAFETY: bind keeps the drawing and the scene library readable.
            unsafe { SurfaceLookup::active(self.plan.as_ptr().cast_mut()) }
        }

        pub(super) fn set_level(&mut self, level: PlanRef<'a>) {
            self.edit(|scene| scene.level = level.as_ptr().cast_mut());
        }

        pub(super) fn set_room(&mut self, room: i32) {
            self.edit(|scene| scene.room = room);
        }

        /// Whether the faces that follow belong to a solid that a section
        /// view should close with a cap.
        pub(super) fn set_section(&mut self, solid: bool) {
            self.edit(|scene| scene.section_solid = solid);
        }

        pub(super) fn with_section<R>(
            &mut self,
            solid: bool,
            draw: impl FnOnce(&mut Self) -> R,
        ) -> R {
            let _previous = self.hold(|scene| &mut scene.section_solid, solid);
            draw(self)
        }

        /// Draw panes of glass. They go to the glass sink when there is one
        /// and leave the section counter alone.
        pub(super) fn with_glazing<R>(&mut self, draw: impl FnOnce(&mut Self) -> R) -> R {
            let previous = std::mem::replace(&mut self.glazing, true);
            let result = draw(self);
            self.glazing = previous;
            result
        }

        /// Draw solid faces as glass, for a wall that is made of it. The
        /// faces still count as solids. Without a glass sink nothing changes.
        pub(super) fn with_glass_walls<R>(
            &mut self,
            glass: bool,
            draw: impl FnOnce(&mut Self) -> R,
        ) -> R {
            let sink = self.header(|scene| scene.glass);
            let _previous =
                (glass && !sink.is_null()).then(|| self.hold(|scene| &mut scene.triangle, sink));
            draw(self)
        }

        /// Draw faces that are only seen in section. Nothing is drawn when
        /// the scene has no sink for them.
        pub(super) fn with_cut_only(&mut self, draw: impl FnOnce(&mut Self)) {
            let sink = self.header(|scene| scene.cut_only);
            if !sink.is_null() {
                let _previous = self.hold(|scene| &mut scene.triangle, sink);
                draw(self);
            }
        }

        /// Detect the rooms of a level, and share them with native model code
        /// while `draw` runs. The slot is always empty afterwards.
        pub(super) fn with_rooms<R>(
            &mut self,
            level: PlanRef<'a>,
            draw: impl FnOnce(&mut Self, FaceView<'_>) -> R,
        ) -> R {
            // Native passes follow the tag and wall links of these rooms, so
            // the rooms can only come from the drawing of this scene.
            let mut found = DetectedFaces::new(self.plan, level.id());
            let mut slot = self.hold(|scene| &mut scene.faces, found.as_ptr_for_read());
            slot.previous = null_mut();
            draw(self, FaceView::detected(&found))
        }

        /// Find the chimneys, and optionally the ground, for native model
        /// code to share while `draw` runs.
        pub(super) fn with_geometry<R>(
            &mut self,
            terrain: bool,
            draw: impl FnOnce(&mut Self, &[Chimney]) -> R,
        ) -> R {
            // SAFETY: bind gives this pass the scene, its drawing and its
            // terrain. The guard drops here, inside any outer guard.
            let geometry = unsafe { SceneGeometry::bind(self.scene, terrain) };
            draw(self, &geometry.stacks)
        }

        /// Draw on behalf of one node of the drawing.
        pub(super) fn owned_by<R>(
            &mut self,
            owner: PlanRef<'a>,
            draw: impl FnOnce(&mut SceneOutput<'a>) -> R,
        ) -> R {
            let sink = Self {
                owners: PhantomData,
                ..*self
            };
            draw(&mut SceneOutput { sink, owner })
        }

        /// Announce the object and layer of the faces that follow.
        pub(super) fn part(&mut self, owner: PlanRef<'a>, layer: &'a CStr) {
            // SAFETY: bind supplies the callback. The owner is null or part
            // of the drawing, and the layer name is terminated.
            unsafe {
                scene_part(
                    self.scene.as_ptr(),
                    owner.as_ptr().cast_mut(),
                    layer.as_ptr().cast_mut(),
                );
            }
        }

        /// Announce a layer whose faces have no single owner.
        pub(super) fn layer(&mut self, layer: &'a CStr) {
            self.part(PlanRef::empty(), layer);
        }

        /// Start another solid. `always` also counts it outside a section.
        fn count_cut(&mut self, always: bool) {
            if self.glazing {
                return;
            }
            self.edit(|scene| {
                if always || scene.section_solid {
                    scene.cut_index = scene.cut_index.saturating_add(1);
                }
            });
        }

        /// Give a wall its own section, whatever it draws.
        pub(super) fn next_solid(&mut self) {
            self.count_cut(true);
        }

        /// Count one solid if the faces that follow belong to one.
        pub(super) fn next_section(&mut self) {
            self.count_cut(false);
        }

        /// The color of a named material, or the fallback for none.
        pub(super) fn named_color(&self, name: &CStr, fallback: u32) -> u32 {
            // SAFETY: the trees and the terminated name are only read.
            unsafe {
                plan_color(
                    self.library(),
                    self.plan.as_ptr().cast_mut(),
                    name.as_ptr().cast_mut(),
                    fallback,
                )
            }
        }

        /// Look up, and record in the book, the finish of one surface.
        pub(super) fn surface(
            &mut self,
            owner: PlanRef<'a>,
            slot: &CStr,
            base: &CStr,
            fallback: u32,
        ) -> u32 {
            // SAFETY: the book retains only the owner, which lives as long as
            // the drawing. The slot is copied and the base name is read here.
            // The lookup never calls back into the scene.
            unsafe {
                surface_finish(
                    self.scene.as_ptr(),
                    owner.as_ptr().cast_mut(),
                    slot.as_ptr().cast_mut(),
                    base.as_ptr().cast_mut(),
                    fallback,
                )
            }
        }

        /// The finish of a surface without a base material of its own.
        pub(super) fn finish(&mut self, owner: PlanRef<'a>, slot: &CStr, fallback: u32) -> u32 {
            self.surface(owner, slot, c"", fallback)
        }

        /// The finish of a surface that has a named default material.
        pub(super) fn named_finish(
            &mut self,
            owner: PlanRef<'a>,
            slot: &CStr,
            name: &CStr,
            fallback: u32,
        ) -> u32 {
            let color = self.named_color(name, fallback);
            self.finish(owner, slot, color)
        }

        /// The finish of a wall face beside one room.
        pub(super) fn wall_finish(
            &mut self,
            wall: PlanRef<'a>,
            graph: FaceView<'_>,
            left: bool,
            room: i32,
            fallback: u32,
        ) -> u32 {
            let slot = wall_side_slot(self.plan, graph, wall, left, room);
            let _previous = self.hold(|scene| &mut scene.room, room);
            self.finish(wall, fixed_cstr(&slot), fallback)
        }

        /// The finish under a roof plane. A dormer's planes share its soffit.
        pub(super) fn soffit(&mut self, roof: PlanRef<'a>, fallback: u32) -> u32 {
            if roof.is_null() {
                return fallback;
            }
            let owner = roof_owner(self.plan, roof);
            let name = self.plan.settings().text(c"roofSoffitMaterial");
            self.named_finish(owner, c"soffit", name, 15856105)
        }

        /// Send one face to a triangle sink. The sink and its context are
        /// read afresh for each face, and paired for the whole call.
        fn emit(&mut self, [a, b, c]: [V3; 3], rgb: u32, glass: bool) {
            let (sink, user) = self.header(|scene| {
                let sink = if glass && !scene.glass.is_null() {
                    scene.glass
                } else {
                    scene.triangle
                };
                (sink, scene.user)
            });
            // SAFETY: bind pairs this context with both sinks, and no
            // reference to the scene is alive while the callback runs.
            unsafe { sink.emit(user, a, b, c, rgb) };
        }

        pub(super) fn triangle(&mut self, a: V3, b: V3, c: V3, rgb: u32) {
            self.emit([a, b, c], rgb, self.glazing);
        }

        pub(super) fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, rgb: u32) {
            for [x, y, z] in quad_triangles(a, b, c, d) {
                self.triangle(x, y, z, rgb);
            }
        }

        /// Draw a closed prism, which counts as one solid for section cuts.
        pub(super) fn prism(
            &mut self,
            corners: [V; 4],
            low: f64,
            high: [f64; 4],
            rgb: u32,
            side: u32,
        ) {
            self.count_cut(false);
            for face in prism_faces(corners, low, high) {
                let [a, b, c, d] = face.corners;
                self.quad(a, b, c, d, if face.side { side } else { rgb });
            }
        }

        /// Draw a box with four corners, from `low` to `high`.
        pub(super) fn block(&mut self, corners: [V; 4], low: f64, high: f64, rgb: u32, side: u32) {
            if high <= low {
                return;
            }
            self.prism(corners, low, [high; 4], rgb, side);
        }

        pub(super) fn beam(&mut self, a: V, b: V, width: f64, low: f64, high: f64, rgb: u32) {
            self.block(beam_points(a, b, width), low, high, rgb, rgb);
        }

        /// Draw a slab with side walls, a top and an underside. It follows
        /// the roof plane if there is one, or else lies flat at `top`.
        pub(super) fn slab(
            &mut self,
            ring: &[V],
            top: f64,
            depth: f64,
            roof: PlanRef<'a>,
            rgb: u32,
        ) {
            if !(3..=8192).contains(&ring.len()) {
                return;
            }
            self.count_cut(false);
            let under = self.soffit(roof, rgb);
            slab_faces(
                ring,
                depth,
                |p| sheet_height(roof, top, p),
                rgb,
                under,
                |[a, b, c], color| self.triangle(a, b, c, color),
            );
        }

        pub(super) fn flat_slab(&mut self, ring: &[V], top: f64, depth: f64, rgb: u32) {
            self.slab(ring, top, depth, PlanRef::empty(), rgb);
        }

        /// Draw a sheet with its openings cut out. A sheet that cannot be cut
        /// is drawn as a plain slab.
        pub(super) fn sheet(
            &mut self,
            profile: &SheetProfile<'_>,
            top: f64,
            depth: f64,
            roof: PlanRef<'a>,
            rgb: u32,
        ) {
            self.count_cut(true);
            self.with_section(depth > 0.001, |s| {
                let under = s.soffit(roof, rgb);
                let area = profile.fill_triangles(
                    depth,
                    |p| sheet_height(roof, top, p),
                    rgb,
                    under,
                    |[a, b, c], color| s.triangle(a, b, c, color),
                );
                if area < 0. {
                    s.slab(profile.outline, top, depth, roof, rgb);
                }
            });
        }

        pub(super) fn flat_sheet(
            &mut self,
            profile: &SheetProfile<'_>,
            top: f64,
            depth: f64,
            rgb: u32,
        ) {
            self.sheet(profile, top, depth, PlanRef::empty(), rgb);
        }

        /* Model code that still lives behind the C ABI in other files. Each
        call runs under the contract given to bind, which is the contract
        these passes ask for. None of them keeps the scene pointer. */

        pub(super) fn terrain(&mut self) {
            let plan = self.plan.as_ptr().cast_mut();
            // SAFETY: the scene and its ground are bound, with no contours.
            unsafe {
                terrain_mesh(plan, self.scene.as_ptr(), None, null_mut());
                terrain_skirt(self.scene.as_ptr());
            }
        }

        pub(super) fn landscape(&mut self) {
            // SAFETY: the bound scene and its ground are live.
            unsafe { landscape_model(self.scene.as_ptr()) };
        }

        pub(super) fn moldings(&mut self) {
            // SAFETY: the bound scene shares its current rooms.
            unsafe { molding_model(self.scene.as_ptr()) };
        }

        pub(super) fn corner_trim(&mut self) {
            // SAFETY: the bound scene shares its current rooms.
            unsafe { corner_model(self.scene.as_ptr()) };
        }

        pub(super) fn chimneys(&mut self) {
            // SAFETY: the bound scene shares the chimneys of this pass.
            unsafe { chimney_model(self.scene.as_ptr()) };
        }

        pub(super) fn framing_members(&mut self) {
            // SAFETY: the bound scene and drawing are live.
            unsafe { framing_model(self.scene.as_ptr()) };
        }

        pub(super) fn opening(&mut self, opening: PlanRef<'a>, wall: PlanRef<'a>, sill: f64) {
            // SAFETY: both nodes outlive the book, and the current rooms are
            // shared by the scene.
            unsafe {
                opening_model(
                    self.scene.as_ptr(),
                    opening.as_ptr().cast_mut(),
                    wall.as_ptr().cast_mut(),
                    sill,
                );
            }
        }

        /// Draw a pipe or a duct, highlighted when the scene asks for it.
        pub(super) fn run(&mut self, run: PlanRef<'a>) {
            let overlay = self.header(|scene| scene.xray);
            // SAFETY: the run outlives the book of this bound scene.
            unsafe { run_model(self.scene.as_ptr(), run.as_ptr().cast_mut(), overlay) };
        }

        /// Draw an object that has a built-in shape. False if it has none.
        pub(super) fn fixture(&mut self, item: PlanRef<'a>, base: f64) -> bool {
            // SAFETY: the item outlives the book of this bound scene.
            unsafe { item_mesh(self.scene.as_ptr(), item.as_ptr().cast_mut(), base) }
        }

        /// Draw a plant from its catalog entry.
        pub(super) fn plant(&mut self, item: PlanRef<'a>, definition: PlanRef<'_>, base: f64) {
            // SAFETY: the item outlives the book of this bound scene, and the
            // catalog entry is only read.
            unsafe {
                plant_model(
                    self.scene.as_ptr(),
                    item.as_ptr().cast_mut(),
                    definition.as_ptr().cast_mut(),
                    base,
                );
            }
        }

        /// The openings of a roof plane, with room for every chimney.
        pub(super) fn roof_cuts(&mut self, roof: PlanRef<'_>) -> Option<json::Owned> {
            let cuts = plane_openings(roof).as_ptr().cast_mut();
            let roof = roof.as_ptr().cast_mut();
            // SAFETY: the plane is only read. The result is a detached list.
            unsafe { json::Owned::take_root(stack_roof_cuts(self.scene.as_ptr(), roof, cuts)) }
        }

        /// Openings that a masonry chimney needs in a wall.
        pub(super) fn masonry(&mut self, wall: PlanRef<'_>) -> Option<json::Owned> {
            let wall = wall.as_ptr().cast_mut();
            // SAFETY: the wall is only read. The result is a detached list.
            unsafe { json::Owned::take_root(masonry_cuts(self.scene.as_ptr(), wall)) }
        }

        /// The material on most outside walls, which other siding follows.
        pub(super) fn exterior_material(&self) -> &'a CStr {
            let (library, faces) = self.header(|scene| (scene.lib, scene.faces));
            let plan = self.plan.as_ptr().cast_mut();
            // SAFETY: the trees and the shared rooms are only read. The name
            // is terminated and belongs to the drawing, a library or a static.
            unsafe { CStr::from_ptr(exterior_finish(library, plan, faces)) }
        }
    }

    /// A synchronous pass through a native scene. The material book can keep
    /// the current owner after drawing, so owners come from the plan. Temporary
    /// geometry can only supply points and cuts, never a material owner.
    pub(crate) struct SceneOutput<'a> {
        sink: SceneSink<'a>,
        owner: PlanRef<'a>,
    }

    impl<'a> SceneOutput<'a> {
        /// # Safety
        /// The scene and its callbacks satisfy scene_build for this pass. The
        /// initial owner is null or readable throughout this pass. When a
        /// book is present the material owner also lives through every use
        /// of that book, including a permanent proxy for temporary geometry.
        pub(crate) unsafe fn bind(scene: *mut Scene, owner: *mut Json) -> Self {
            let ptr = NonNull::new(scene).expect("live scene");
            // SAFETY: the scene and owner belong to the active build.
            let (sink, owner) = unsafe { (SceneSink::bind(ptr), PlanRef::from_raw(owner)) };
            Self { sink, owner }
        }

        /// # Safety
        /// The same guarantees as bind apply to this local scene copy,
        /// including a stable proxy if the owner is temporary. The pass
        /// cannot outlive the stack slot used to hold this copy.
        pub(crate) unsafe fn local(scene: &'a mut Scene, owner: *mut Json) -> Self {
            // SAFETY: forwarded from the caller.
            unsafe { Self::bind(scene, owner) }
        }

        /// Select the room at the opening without changing the room that
        /// the next part of the scene will use.
        pub(crate) fn wall_paint(&mut self, left: bool, position: V) -> u32 {
            let wall = self.owner;
            let faces = self.sink.header(|scene| scene.faces);
            if faces.is_null() {
                let name = if left { c"left" } else { c"right" };
                return self.sink.finish(wall, name, 16052454);
            }
            // SAFETY: bind pins the graph for this lookup.
            let graph = unsafe { FaceView::from_raw(faces) };
            let room = nearest_room(graph.edges(), wall.as_ptr().cast_mut(), left, position);
            self.sink.wall_finish(wall, graph, left, room, 16052454)
        }

        pub(crate) fn plan(&self) -> PlanRef<'a> {
            self.sink.plan
        }

        pub(crate) fn owner(&self) -> PlanRef<'a> {
            self.owner
        }

        pub(crate) fn framing(&self) -> bool {
            self.sink.framing
        }

        pub(crate) fn part(&mut self, collection: &CStr, index: Option<i32>, layer: &'static CStr) {
            let parent = self.sink.plan.field(collection);
            self.owner = index.map_or(parent, |i| parent.at(i));
            self.sink.part(self.owner, layer);
        }

        /// The room influences material selection and section output. The
        /// previous value must survive nested draws and early returns.
        pub(crate) fn with_room_at<R>(&mut self, at: V, draw: impl FnOnce(&mut Self) -> R) -> R {
            let (faces, mut room) = self.sink.header(|scene| (scene.faces, scene.room));
            if !faces.is_null() {
                // SAFETY: bind keeps the graph alive for this lookup.
                room = unsafe { FaceView::from_raw(faces) }.room_at(at);
            }
            let _previous = self.sink.hold(|scene| &mut scene.room, room);
            draw(self)
        }

        /// Resolve material owners from the drawing that backs this book.
        /// A temporary layout can supply an identity, never its own storage.
        pub(crate) fn for_item(&mut self, collection: &CStr, item: PlanRef<'_>) -> SceneOutput<'_> {
            let plan = self.sink.plan;
            SceneOutput {
                sink: SceneSink {
                    scene: self.sink.scene,
                    plan,
                    framing: self.sink.framing,
                    glazing: self.sink.glazing,
                    owners: PhantomData,
                },
                owner: plan
                    .field(collection)
                    .resolve_child(item.as_ptr().cast_mut()),
            }
        }

        pub(crate) fn has_book(&self) -> bool {
            self.sink.header(|scene| !scene.book.is_null())
        }

        pub(crate) fn floor_base(&self, library: PlanRef<'_>) -> f64 {
            let (graph, index) = self.sink.header(|scene| (scene.faces, scene.room));
            let level = self.sink.level();
            let base = level.num(c"elevation");
            // SAFETY: bind pins the optional room graph for this lookup.
            let Some(room) = unsafe { FaceView::from_raw(graph) }.room(index) else {
                return base;
            };
            let plan = self.sink.plan;
            let tag = plan.field(c"roomTags").resolve_child(room.tag);
            base + room_base_offset(library, plan, level, tag)
        }

        pub(crate) fn in_section<R>(
            &mut self,
            solid: bool,
            draw: impl FnOnce(&mut Self) -> R,
        ) -> R {
            let _previous = self.sink.hold(|scene| &mut scene.section_solid, solid);
            draw(self)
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
            self.sink.count_cut(true);
            self.in_section(depth > 0.001, |s| {
                let area = profile.fill_triangles(
                    depth,
                    |_| top,
                    color,
                    color,
                    |tri, rgb| emit(s, tri, rgb),
                );
                if area < 0. {
                    s.sink.count_cut(false);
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
            self.sink.count_cut(false);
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

        pub(crate) fn material(&mut self, slot: &'static CStr, fallback: u32) -> u32 {
            self.sink.finish(self.owner, slot, fallback)
        }

        pub(crate) fn surface(&mut self, slot: &CStr, base: &CStr, fallback: u32) -> u32 {
            self.sink.surface(self.owner, slot, base, fallback)
        }

        /// Mark just the material lookup. The triangle callback must see
        /// the caller's original molding index.
        pub(crate) fn molding_surface(
            &mut self,
            index: i32,
            slot: &CStr,
            base: &CStr,
            fallback: u32,
        ) -> u32 {
            let marked = index.saturating_add(1);
            let _previous = self.sink.hold(|scene| &mut scene.molding, marked);
            self.surface(slot, base, fallback)
        }

        pub(crate) fn triangle(&mut self, a: V3, b: V3, c: V3, color: u32) {
            self.sink.triangle(a, b, c, color);
        }

        pub(crate) fn face(&mut self, points: [V3; 3], color: u32, glass: bool) {
            self.sink.emit(points, color, glass || self.sink.glazing);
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
            self.sink.count_cut(false);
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
            self.sink.beam(a, b, width, low, high, color);
        }

        pub(crate) fn block(&mut self, points: [V; 4], low: f64, high: f64, color: u32) {
            self.sink.block(points, low, high, color, color);
        }

        pub(crate) fn panel(&mut self, points: &[V], top: f64, depth: f64, color: u32) {
            self.sink.flat_slab(points, top, depth, color);
        }

        pub(crate) fn sheet(
            &mut self,
            profile: &SheetProfile<'_>,
            top: f64,
            depth: f64,
            color: u32,
        ) {
            self.sink.flat_sheet(profile, top, depth, color);
        }

        pub(crate) fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, color: u32) {
            self.sink.quad(a, b, c, d, color);
        }
    }
}
pub(crate) use output::SceneOutput;
use output::SceneSink;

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

/// Something that interrupts a wall: an opening, or a recess for masonry.
/// The sizes are relative to the wall, with `sill` above its base.
#[derive(Clone, Copy)]
struct WallGap<'a> {
    offset: f64,
    width: f64,
    sill: f64,
    height: f64,
    /// The window or door to draw. A recess has none.
    opening: Option<PlanRef<'a>>,
}

impl<'a> WallGap<'a> {
    fn new(row: PlanRef<'_>, opening: Option<PlanRef<'a>>) -> Self {
        Self {
            offset: row.num(c"offset"),
            width: row.num(c"width"),
            sill: row.num(c"sill"),
            height: row.num(c"height"),
            opening: opening.filter(|_| !row.flag(c"masonryCut")),
        }
    }
}

/// The gaps of a wall from its start to its end. An opening comes before a
/// recess at the same place.
fn wall_gaps<'a>(
    plan: PlanRef<'a>,
    wall: PlanRef<'_>,
    masonry: Option<json::Owned>,
) -> Vec<WallGap<'a>> {
    let mut gaps: Vec<_> = plan
        .field(c"openings")
        .children()
        .filter(|row| row.is(c"wallId", wall.id()))
        .map(|row| WallGap::new(row, Some(row)))
        .collect();
    if let Some(rows) = &masonry {
        gaps.extend(rows.view().children().map(|row| WallGap::new(row, None)));
    }
    gaps.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    gaps
}

/// Draws a window or a door with its own layer, outside the wall's section.
fn wall_opening<'a>(s: &mut SceneSink<'a>, wall: PlanRef<'a>, opening: PlanRef<'a>, sill: f64) {
    let layer = if opening.is(c"kind", c"window") {
        c"windows"
    } else {
        c"doors"
    };
    if !shown(s.plan(), c"openings", opening, layer) {
        return;
    }
    s.with_section(false, |s| {
        s.part(opening, layer);
        s.opening(opening, wall, sill);
        s.part(wall, c"walls");
    });
}

/// Finishes both faces of a wall, and draws what carries it: a foundation,
/// or the part of the floor that its thickness covers.
fn wall_support<'a>(
    s: &mut SceneSink<'a>,
    body: &WallBody<'_, 'a>,
    ends: [V; 4],
    floor_thickness: f64,
) -> [u32; 2] {
    let &WallBody {
        wall, graph, base, ..
    } = body;
    let plan = s.plan();
    let stem = wall.is(c"kind", c"foundation");
    let fallback = if stem { 11184294 } else { 16052454 };
    let colors = [c"left", c"right"].map(|slot| s.finish(wall, slot, fallback));
    if stem {
        let height = wall.num(c"height");
        s.owned_by(wall, |out| foundation_wall(out, graph, ends, base, height));
    } else if !s.framing() && layer_visible(plan, c"floors", true) {
        let foundation = plan.field(c"foundation");
        let on_slab = foundation.flag(c"built")
            && foundation.is(c"type", c"slab")
            && wall.is(c"levelId", first_site_floor(plan).id());
        if !on_slab {
            s.block(ends, base - floor_thickness, base, 11839897, 11839897);
        }
    }
    colors
}

/// Draws one wall with its openings, or measures a finish region on it.
fn wall_model<'a>(
    s: &mut SceneSink<'a>,
    body: &WallBody<'_, 'a>,
    floor_thickness: f64,
    mut query: Option<&mut WallQuery<'_>>,
) {
    let &WallBody { wall, base, .. } = body;
    match wall.text(c"kind").to_bytes() {
        b"divider" => return,
        b"railing" => {
            if query.is_none() && !s.framing() {
                let mut rails = Rails::default();
                rails.wall(s.plan(), wall);
                render_rails(s, &rails);
            }
            return;
        }
        b"slab-footing" => {
            let corners = body.neighbors.outline(wall);
            let low = base - fmax(1., wall.num(c"height"));
            let left = s.finish(wall, c"left", 11184294);
            let right = s.finish(wall, c"right", 11184294);
            s.block(corners, low, base - 0.0625, left, right);
            return;
        }
        _ => {}
    }
    let len = length(wall.direction());
    let masonry = s.masonry(wall);
    let gaps = wall_gaps(s.plan(), wall, masonry);
    let ends = body.neighbors.outline(wall);
    let colors = if query.is_none() {
        wall_support(s, body, ends, floor_thickness)
    } else {
        [0; 2]
    };
    let side = mul(perp(unit(wall.direction())), wall.num(c"thickness") / 2.);
    // A stretch from `a` to `b`, between two heights above the base.
    let piece = |[a, b]: [f64; 2], [low, high]: [f64; 2]| {
        let (p, q) = (wall.along(a), wall.along(b));
        WallPiece {
            corners: [add(p, side), add(q, side), sub(q, side), sub(p, side)],
            a,
            b,
            low,
            high,
            heights: [0.; 2],
            colors,
        }
    };
    let mut start = 0.;
    for gap in gaps {
        let a = clamp(gap.offset - gap.width / 2., start, len);
        let b = clamp(gap.offset + gap.width / 2., a, len);
        if a > start {
            let mut solid = piece([start, a], [0., 1000000.]);
            if start == 0. {
                (solid.corners[0], solid.corners[3]) = (ends[0], ends[3]);
            }
            profiled_wall(s, body, solid, query.as_deref_mut());
        }
        let sill = base + gap.sill;
        let top = sill + gap.height;
        for band in [[0., sill - base], [top - base, 1000000.]] {
            profiled_wall(s, body, piece([a, b], band), query.as_deref_mut());
        }
        if let Some(opening) = gap.opening.filter(|_| query.is_none()) {
            wall_opening(s, wall, opening, sill);
        }
        start = b;
    }
    if len > start {
        let mut solid = piece([start, len], [0., 1000000.]);
        if start == 0. {
            (solid.corners[0], solid.corners[3]) = (ends[0], ends[3]);
        }
        (solid.corners[1], solid.corners[2]) = (ends[1], ends[2]);
        profiled_wall(s, body, solid, query);
    }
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
    let mut scene = Scene {
        lib,
        plan: drawing.as_ptr().cast_mut(),
        level: level.as_ptr().cast_mut(),
        faces,
        ..Scene::default()
    };
    // SAFETY: the caller keeps the drawing, library and graph live. The
    // local scene has no callbacks and no book, and outlives its sink.
    let (mut sink, graph) = unsafe {
        (
            SceneSink::bind(std::ptr::NonNull::from(&mut scene)),
            FaceView::from_raw(faces),
        )
    };
    let body = WallBody {
        // The same node, with the lifetime of the drawing in the sink.
        wall: sink.plan().field(c"walls").find_id(region.text(c"wallId")),
        neighbors: WallSet::all(walls),
        graph,
        profile,
        base: level.num(c"elevation"),
    };
    let mut query = WallQuery { region, area: 0. };
    // This uses the same clipping as the 3D wall.
    sink.with_geometry(false, |s, _| {
        wall_model(s, &body, 0., Some(&mut query));
    });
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
    // SAFETY: forwarded from the caller. Null nodes and lists read as empty.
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
    // SAFETY: the plane is only read here, by the caller's contract.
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
    e.a.x + (e.b.x - e.a.x) * ((y - e.a.y) / (e.b.y - e.a.y))
}

fn shear(q: V) -> f64 {
    q.y + q.x * 0.23716349f64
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
#[derive(Copy, Clone, Default)]
struct HeightPlane {
    slope: V,
    offset: f64,
    /// The ring that limits this plane, or zero when nothing does.
    zone: i32,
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
    /// The walls that the edges refer to.
    walls: PlanRef<'a>,
    level: f64,
    measure: Option<&'a mut RoomMeasure>,
    /// At most [`MAX_PLANES`] height planes.
    planes: Vec<HeightPlane>,
    // Where a porch roof ends, continue the user-defined shed slope.
    shed: Option<HeightPlane>,
    cutouts: Vec<(i32, i32)>,
}

impl Envelope<'_> {
    /// Two slots stay free for the fallback slopes of the room itself.
    fn full(&self) -> bool {
        self.planes.len() >= MAX_PLANES - 2
    }

    /// Raise the walls that the edges of one facet meet.
    fn raise_walls(&mut self, pts: &[V], plane: HeightPlane) {
        let Some(rises) = self.rises.as_deref_mut() else {
            return;
        };
        for (i, &x) in pts.iter().enumerate() {
            let y = pts[(i + 1) % pts.len()];
            if dist(x, y) < 1e-06 {
                continue;
            }
            let Some(j) = side_holding(self.ring, x, y) else {
                continue;
            };
            let Some(&side) = self.sides.get(j) else {
                continue;
            };
            let Some(e) = side_stretch(self.edges, side) else {
                continue;
            };
            let wall = self.walls.resolve_child(e.wall);
            let fixed = matches!(
                wall.text(c"kind").to_bytes(),
                b"railing" | b"deck-railing" | b"divider" | b"half"
            );
            if wall.has(c"heightB") || fixed {
                continue;
            }
            let origin = wall.point(c"a");
            let axis = unit(wall.direction());
            let (a0, b0) = (self.ring[j], self.ring[(j + 1) % self.ring.len()]);
            let (a, b) = if side & 1 != 0 {
                (e.b, e.a)
            } else {
                (e.a, e.b)
            };
            // The ends of the wall stretch stand in for room corners.
            let position = |p: V| {
                let on_wall = if dist(p, a0) < 0.0001 {
                    a
                } else if dist(p, b0) < 0.0001 {
                    b
                } else {
                    p
                };
                dot(sub(on_wall, origin), axis)
            };
            let height = |p: V| (plane.offset - self.level) + dot(p, plane.slope);
            add_profile(
                rises,
                wall,
                [position(x), position(y)],
                [height(x), height(y)],
                0,
            );
        }
    }

    /// Add one facet to the measurements of the room.
    fn measure_facet(&mut self, pts: &[V], plane: HeightPlane) {
        let Some(measure) = self.measure.as_deref_mut() else {
            return;
        };
        measure.board += fabs(outline_area(pts)) * hypot(1., length(plane.slope));
        for &p in pts {
            measure.peak = fmax(
                measure.peak,
                (plane.offset + dot(p, plane.slope)) - self.level,
            );
        }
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

/// Reports one flat facet of a ceiling, and draws it when there is a sink.
fn ceiling_facet(
    s: Option<&mut SceneSink<'_>>,
    env: &mut Envelope<'_>,
    pts: &[V],
    plane: HeightPlane,
    thickness: f64,
    rgb: u32,
) {
    if pts.len() < 3 {
        return;
    }
    env.measure_facet(pts, plane);
    env.raise_walls(pts, plane);
    let Some(s) = s else { return };
    let mut a: Vec<V3> = Vec::with_capacity(pts.len());
    let mut b: Vec<V3> = Vec::with_capacity(pts.len());
    for (k, &p) in pts.iter().enumerate() {
        let z = plane.offset + dot(p, plane.slope);
        a.push(xyz(p, z));
        b.push(xyz(p, z + thickness));
        if k >= 2 {
            s.triangle(a[0], a[k - 1], a[k], rgb);
            s.triangle(b[0], b[k], b[k - 1], rgb);
        }
    }
    for k in 0..pts.len() {
        let j = (k + 1) % pts.len();
        s.quad(a[k], b[k], b[j], a[j], rgb);
    }
}

/// The part of `corners` where plane `k` is the lowest of all. The first of
/// several equal planes wins. Returns fewer than three points for none.
fn lowest_part(corners: [V; 4], active: &[HeightPlane], k: usize) -> Vec<V> {
    let best = active[k];
    let mut a = [V::default(); 200];
    let mut b = [V::default(); 200];
    let mut n = 4;
    a[..4].copy_from_slice(&corners);
    for (j, other) in active.iter().enumerate() {
        if n < 3 {
            break;
        }
        if k == j {
            continue;
        }
        let normal = sub(other.slope, best.slope);
        let delta = best.offset - other.offset;
        if length(normal) < 1e-09 {
            if delta > 1e-07 || (fabs(delta) <= 1e-07 && j < k) {
                n = 0;
            }
            continue;
        }
        n = clip_into(&a[..n], normal, delta, &mut b);
        a[..n].copy_from_slice(&b[..n]);
    }
    a[..n].to_vec()
}

/// Each strip has a constant set of overlying roofs and floors. Clip their
/// planes against one another so ridges and changes of height stay sharp.
fn envelope_strip(
    mut s: Option<&mut SceneSink<'_>>,
    env: &mut Envelope<'_>,
    state: &[bool],
    corners: [V; 4],
    depth: f64,
    rgb: u32,
) {
    let base = HeightPlane {
        slope: V::default(),
        offset: env.low,
        zone: 0,
    };
    let covers = |zone: i32| {
        zone == 0
            || usize::try_from(zone).ok().and_then(|z| state.get(z)) == Some(&true)
                && !env
                    .cutouts
                    .iter()
                    .any(|&(face, hole)| face == zone && state.get(hole as usize) == Some(&true))
    };
    let active: Vec<HeightPlane> = env
        .planes
        .iter()
        .copied()
        .filter(|p| covers(p.zone))
        .collect();
    if active.is_empty() {
        ceiling_facet(s, env, &corners, env.shed.unwrap_or(base), depth, rgb);
        return;
    }
    for (k, &best) in active.iter().enumerate() {
        let part = lowest_part(corners, &active, k);
        if part.len() < 3 {
            continue;
        }
        if length(best.slope) < 1e-09 {
            let plane = if best.offset < base.offset {
                base
            } else {
                best
            };
            ceiling_facet(s.as_deref_mut(), env, &part, plane, depth, rgb);
            continue;
        }
        // Above the lowest height the slope counts, and below it the base.
        let mut clipped = [V::default(); 200];
        let m = clip_into(&part, best.slope, base.offset - best.offset, &mut clipped);
        ceiling_facet(s.as_deref_mut(), env, &clipped[..m], best, depth, rgb);
        let m = clip_into(
            &part,
            mul(best.slope, -1.),
            best.offset - base.offset,
            &mut clipped,
        );
        ceiling_facet(s.as_deref_mut(), env, &clipped[..m], base, depth, rgb);
    }
}

/// Fills a ceiling outline with the facets of its envelope. Returns -1 when
/// the outline cannot be swept.
fn sweep_envelope(
    mut s: Option<&mut SceneSink<'_>>,
    profile: &SheetProfile<'_>,
    env: &mut Envelope<'_>,
    depth: f64,
    rgb: u32,
) -> f64 {
    profile.sweep(Some(env.holes), &mut |strip| {
        if let Strip::Envelope {
            state,
            left,
            right,
            y0,
            y1,
        } = strip
        {
            let corners = strip_corners(left, right, y0, y1);
            envelope_strip(s.as_deref_mut(), env, state, corners, depth, rgb);
        }
    })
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
                if ring != 0 && envelope_holes.is_none_or(|holes| ring <= holes) {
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

    /// Sends the triangles of a cut sheet to `emit`. Returns its area, or a
    /// negative value when the caller should draw the plain outline.
    fn fill_triangles(
        &self,
        depth: f64,
        mut height: impl FnMut(V) -> f64,
        rgb: u32,
        under: u32,
        mut emit: impl FnMut([V3; 3], u32),
    ) -> f64 {
        self.sweep(None, &mut |strip| {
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
                    &mut height,
                    rgb,
                    under,
                    &mut emit,
                );
            }
        })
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
    // SAFETY: both nodes are only read here, by the caller's contract.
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
    // SAFETY: the plane is only read here, by the caller's contract.
    plane_footprint_area(unsafe { PlanRef::from_raw(r) })
}

/// Faces of a beam whose top runs from `from` to `to` and whose depth runs
/// from `ha` to `hb`, in emit order: four sides, the top, the bottom.
fn taper_faces([a, b]: [V; 2], [from, to]: [f64; 2], w: f64, [ha, hb]: [f64; 2]) -> [[V3; 4]; 6] {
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

/// Draws a beam with its top at `tops` and its depth at both ends.
fn tapered_beam(
    s: &mut SceneSink<'_>,
    ends: [V; 2],
    tops: [f64; 2],
    w: f64,
    depths: [f64; 2],
    rgb: u32,
) {
    if dist(ends[0], ends[1]) < 1e-05 || fmax(depths[0], depths[1]) < 1e-05 {
        return;
    }
    s.next_section();
    for [p0, p1, p2, p3] in taper_faces(ends, tops, w, depths) {
        s.quad(p0, p1, p2, p3, rgb);
    }
}

fn pitched_beam(s: &mut SceneSink<'_>, ends: [V; 2], tops: [f64; 2], w: f64, h: f64, rgb: u32) {
    tapered_beam(s, ends, tops, w, [h, h], rgb);
}

/// Lowest height for a rail at `t`, where it follows a flight below.
fn lower_rail(r: &RailRun, t: f64) -> f64 {
    if r.follows {
        r.lower_a + (r.lower_b - r.lower_a) * t
    } else {
        f64::NEG_INFINITY
    }
}

/// Draws a bar along a rail, cut short where the flight below rises to it.
fn rail_crossbar(
    s: &mut SceneSink<'_>,
    r: &RailRun,
    above: f64,
    [width, height]: [f64; 2],
    rgb: u32,
) {
    let mut a = r.a;
    let mut b = r.b;
    if r.follows {
        let low = (r.za + above) - height;
        if fmin(r.lower_a, r.lower_b) >= low {
            return;
        }
        if fmax(r.lower_a, r.lower_b) > low {
            let mid = add(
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
    let tops = [r.za + above, r.zb + above];
    pitched_beam(s, [a, b], tops, width, height, rgb);
}

/// Draws a panel between two positions and two heights along a rail. It is
/// split where its lower edge starts to follow the flight below.
fn rail_panel(
    s: &mut SceneSink<'_>,
    r: &RailRun,
    [mut a, b]: [f64; 2],
    [top, bottom]: [f64; 2],
    width: f64,
    rgb: u32,
) {
    let d = sub(r.b, r.a);
    let dz = r.zb - r.za;
    if r.follows && fabs(r.lower_b - r.lower_a) > 0.0001 {
        let mid = ((r.za + bottom) - r.lower_a) / (r.lower_b - r.lower_a);
        if mid > a + 1e-06 && mid < b - 1e-06 {
            rail_panel(s, r, [a, mid], [top, bottom], width, rgb);
            a = mid;
        }
    }
    let ends = [a, b];
    let tops = ends.map(|t| top + r.za + dz * t);
    let depths = [0, 1].map(|i| {
        let t = ends[i];
        tops[i] - fmax(bottom + r.za + dz * t, lower_rail(r, t))
    });
    let points = ends.map(|t| add(r.a, mul(d, t)));
    tapered_beam(s, points, tops, width, depths, rgb);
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

/// # Safety
/// The owner is null or readable, and the style is null or terminated.
#[no_mangle]
pub unsafe extern "C" fn deck_rail_material(o: *mut Json, style: *mut i8) -> *mut i8 {
    let style = if style.is_null() {
        c""
    } else {
        // SAFETY: the caller supplies terminated text.
        unsafe { std::ffi::CStr::from_ptr(style) }
    };
    // SAFETY: the owner is only read. The result belongs to it or is static.
    rail_finish_name(unsafe { PlanRef::from_raw(o) }, style)
        .as_ptr()
        .cast_mut()
}

/// How many balusters fit between two posts.
fn baluster_count(len: f64, metal: bool) -> i32 {
    let spacing = if metal { 4.5 } else { 5.5 };
    clamp(round(len / spacing) - 1., 1., 4096.) as i32
}

/// The width of one baluster on a deck.
fn baluster_size(metal: bool) -> f64 {
    if metal {
        0.75
    } else {
        1.5
    }
}

/// The finish of deck balusters, which are black when they are metal.
fn baluster_paint<'a>(
    s: &mut SceneSink<'a>,
    owner: PlanRef<'a>,
    style: &std::ffi::CStr,
    metal: bool,
) -> u32 {
    let name = if metal {
        c"metal-black"
    } else {
        rail_finish_name(owner, style)
    };
    s.surface(owner, c"balusters", name, 15986919)
}

/// Fills a deck rail or a gate between two posts.
fn deck_infill<'a>(
    s: &mut SceneSink<'a>,
    owner: PlanRef<'a>,
    [a, b]: [V; 2],
    [base, top]: [f64; 2],
    style: &std::ffi::CStr,
) {
    let len = dist(a, b);
    if len < 1. || top - base <= 6.5 {
        return;
    }
    let u = unit(sub(b, a));
    match style.to_bytes() {
        b"glass" => {
            let from = add(a, mul(u, 0.5));
            let to = sub(b, mul(u, 0.5));
            let clear = s.named_color(c"glass-clear", 11521498);
            s.with_glazing(|s| s.beam(from, to, 0.5, base + 4., top - 2.5, clear));
            return;
        }
        b"cable" => {
            let steel = s.named_color(c"metal-stainless", 13225166);
            for i in 0..100 {
                let z = base + 7.5 + f64::from(3 * i);
                if z >= top - 3. {
                    break;
                }
                s.beam(a, b, 0.25, z, z + 0.25, steel);
            }
            return;
        }
        _ => {}
    }
    let metal = style == c"metal";
    let paint = baluster_paint(s, owner, style, metal);
    if style == c"horizontal" {
        for i in 0..60 {
            let z = base + 6.5 + f64::from(5 * i);
            if z + 3.5 >= top - 2. {
                break;
            }
            s.beam(a, b, 0.75, z, z + 3.5, paint);
        }
        return;
    }
    let size = baluster_size(metal);
    let half = mul(u, size * 0.5);
    let n = baluster_count(len, metal);
    for i in 1..=n {
        let c = add(a, mul(u, (len * f64::from(i)) / f64::from(n + 1)));
        s.beam(
            sub(c, half),
            add(c, half),
            size,
            base + 5.,
            top - 1.5,
            paint,
        );
    }
}

/// Draws one rail of a deck, a porch or the steps beside it.
fn deck_rail_model<'a>(s: &mut SceneSink<'a>, piece: RailPiece<'a>) {
    let (owner, style, r) = (piece.owner, piece.style, piece.run());
    let len = dist(r.a, r.b);
    let height = clamp(r.height, 1., 300.);
    let stairs = r.step > 0.001;
    if len < 0.05 {
        return;
    }
    let u = unit(sub(r.b, r.a));
    let material = rail_finish_name(owner, style);
    let frame = s.surface(owner, c"railing", material, 15986919);
    let columns = r.columns != 0;
    let spans = if columns { r.columns - 1 } else { r.posts + 1 };
    let size = if columns { 5.5 } else { 3.5 };
    let tops = [r.za + height, r.zb + height];
    let width = if stairs { 3.5 } else { 5.5 };
    pitched_beam(s, [r.a, r.b], tops, width, 1.5, frame);
    if !stairs && style != c"glass" {
        s.beam(r.a, r.b, 3.5, r.za + 3.5, r.za + 5., frame);
    }
    let half = mul(u, size * 0.5);
    for i in 0..=spans {
        let p = add(r.a, mul(u, (len * f64::from(i)) / f64::from(spans)));
        if !stairs && i < spans {
            let end = add(p, mul(u, len / f64::from(spans) - size * 0.5));
            let heights = [r.za, r.za + height];
            deck_infill(s, owner, [add(p, half), end], heights, style);
        }
        if columns || (i == 0 && !r.start) || (i == spans && !r.end) {
            continue;
        }
        let base = if i == spans { r.zb } else { r.za };
        let (low, high) = (base - 0.5, base + height + 1.);
        s.beam(sub(p, half), add(p, half), size, low, high, frame);
    }
    if stairs {
        step_balusters(s, owner, style, &r, height);
    }
}

/// Draws the balusters beside deck steps. Each one starts on its own step.
fn step_balusters<'a>(
    s: &mut SceneSink<'a>,
    owner: PlanRef<'a>,
    style: &std::ffi::CStr,
    r: &RailRun,
    height: f64,
) {
    let metal = style == c"metal";
    if !metal && style != c"balusters" {
        return;
    }
    let len = dist(r.a, r.b);
    let u = unit(sub(r.b, r.a));
    let paint = baluster_paint(s, owner, style, metal);
    let width = baluster_size(metal);
    let half = mul(u, width * 0.5);
    let n = baluster_count(len, metal);
    for i in 1..=n {
        let t = f64::from(i) / f64::from(n + 1);
        let d = t * len - 2.25;
        if d < 1. {
            continue;
        }
        let c = add(r.a, mul(u, len * t));
        let base = fmax(r.zb, r.za - (floor(d / 11.) + 1.) * r.step);
        let top = (r.za + height + (r.zb - r.za) * t) - 1.5;
        if top > base + 2. {
            s.beam(sub(c, half), add(c, half), width, base, top, paint);
        }
    }
}

/// The sizes and finishes of one rail inside the house.
struct RailDesign<'a> {
    run: RailRun,
    style: &'a std::ffi::CStr,
    len: f64,
    height: f64,
    /// Width and height of the handrail.
    grip: [f64; 2],
    post: f64,
    picket: f64,
    /// Height of the bottom rail, or zero when there is none.
    low: f64,
    hand: u32,
    baluster: u32,
    newel: u32,
    panel: u32,
}

impl<'a> RailDesign<'a> {
    fn new(s: &mut SceneSink<'a>, piece: RailPiece<'a>) -> Self {
        let (owner, style, run) = (piece.owner, piece.style, piece.run());
        let height = clamp(run.height, 1., 300.);
        let paint = if owner.is(c"type", c"spiral") {
            2434341
        } else {
            16118763
        };
        let steel = style == c"cable";
        let hand = s.finish(owner, c"rail", 12093530);
        let baluster = s.finish(owner, c"baluster", if steel { 13225166 } else { paint });
        let newel = s.finish(owner, c"newel", paint);
        let fill = if style == c"glass" {
            11521498
        } else {
            s.finish(owner, c"left", paint)
        };
        let panel = s.finish(owner, c"panel", fill);
        let level = fabs(run.za - run.zb) < 0.001;
        Self {
            run,
            style,
            len: dist(run.a, run.b),
            height,
            grip: [
                clamp(owner.number(c"handrailWidth", 2.5), 0.5, 24.),
                clamp(owner.number(c"handrailHeight", 1.75), 0.5, height),
            ],
            post: post_width(owner),
            picket: clamp(owner.number(c"balusterWidth", 1.25), 0.25, 10.),
            low: if (run.guard || owner.is(c"kind", c"railing")) && level {
                3.5
            } else {
                0.
            },
            hand,
            baluster,
            newel,
            panel,
        }
    }

    /// The footprint of a square post or baluster at `t` along the rail.
    fn square(&self, t: f64, size: f64) -> [V; 4] {
        let d = sub(self.run.b, self.run.a);
        let angle = atan2(d.y, d.x);
        footprint_points(add(self.run.a, mul(d, t)), angle, size, size)
    }

    /// Draw the top of the rail, a handrail or the cap of a low wall.
    fn draw_top(&self, s: &mut SceneSink<'_>, [width, depth]: [f64; 2]) {
        let (r, h) = (&self.run, self.height);
        let tops = [r.za + h, r.zb + h];
        pitched_beam(s, [r.a, r.b], tops, width, depth, self.hand);
    }

    /// Draw a low wall with a cap in place of a rail.
    fn draw_solid(&self, s: &mut SceneSink<'_>, width: f64) {
        let foot = if self.run.step > 0. { -10. } else { 0. };
        let heights = [self.height - 1.5, foot];
        rail_panel(s, &self.run, [0., 1.], heights, width, self.panel);
        self.draw_top(s, [width + 1.5, 1.5]);
    }

    /// Draw each post, and the glass up to the next one.
    fn draw_posts(&self, s: &mut SceneSink<'_>) {
        let (r, h) = (&self.run, self.height);
        let last = r.posts + 1;
        let count = f64::from(last);
        let dz = r.zb - r.za;
        for j in 0..=last {
            let t = f64::from(j) / count;
            let bottom = r.za + dz * t;
            if self.style == c"glass" && j < last {
                let gap = (self.post * 0.5 + 0.25) / self.len;
                let a = t + gap;
                let b = (t + 1. / count) - gap;
                if b > a {
                    let heights = [h - self.grip[1] - 1., fmax(self.low, 2.) + 1.];
                    s.with_glazing(|s| rail_panel(s, r, [a, b], heights, 0.5, self.panel));
                }
            }
            if (j == 0 && !r.start) || (j == last && !r.end) {
                continue;
            }
            let step = if j == 0 { r.step } else { 0. };
            let foot = fmax(bottom - step, lower_rail(r, t));
            if foot < bottom + h {
                let corners = self.square(t, self.post);
                s.block(corners, foot, bottom + h + 3., self.newel, self.newel);
            }
        }
    }

    /// Draw cables or boards that run along the rail.
    fn draw_bars(&self, s: &mut SceneSink<'_>) {
        let cable = self.style == c"cable";
        let start = fmax(self.low, 2.);
        let span = self.height - self.grip[1] - start;
        let n = if cable {
            clamp(floor(span / 3.), 2., 32.) as i32
        } else if self.style == c"middle" {
            1
        } else {
            4
        };
        let width = if cable {
            0.25
        } else {
            fmax(0.5, self.grip[0] - 1.)
        };
        let rgb = if cable { self.baluster } else { self.hand };
        for i in 1..=n {
            let above = start + (span * f64::from(i)) / f64::from(n + 1) + width * 0.5;
            rail_crossbar(s, &self.run, above, [width, width], rgb);
        }
    }

    /// Whether a baluster at `t` would stand inside a post.
    fn meets_post(&self, t: f64) -> bool {
        let r = &self.run;
        let last = r.posts + 1;
        let nearest = round(t * f64::from(last)) as i32;
        let drawn = if nearest == 0 {
            r.start
        } else {
            nearest != last || r.end
        };
        drawn
            && fabs(t - f64::from(nearest) / f64::from(last)) * self.len
                < self.post * 0.5 + self.picket * 0.5
    }

    fn draw_balusters(&self, s: &mut SceneSink<'_>) {
        let r = &self.run;
        let dz = r.zb - r.za;
        for i in 0..r.pickets {
            let t = (f64::from(i) + 0.5) / f64::from(r.pickets);
            if self.meets_post(t) {
                continue;
            }
            let z = r.za + dz * t;
            let foot = if r.step > 0.001 {
                r.za + r.step * floor((t * dz) / r.step)
            } else {
                z + self.low
            };
            let base = fmax(foot, lower_rail(r, t));
            let top = (z + self.height) - self.grip[1];
            if base < top {
                let corners = self.square(t, self.picket);
                s.block(corners, base, top, self.baluster, self.baluster);
            }
        }
    }
}

/// Draws one rail with its posts, panels and balusters.
fn rail_model<'a>(s: &mut SceneSink<'a>, piece: RailPiece<'a>) {
    let owner = piece.owner;
    if matches!(
        owner.text(c"kind").to_bytes(),
        b"deck-railing" | b"deck" | b"porch"
    ) {
        deck_rail_model(s, piece);
        return;
    }
    let design = RailDesign::new(s, piece);
    let r = &design.run;
    if design.style == c"solid" && !r.wall {
        design.draw_solid(s, clamp(owner.number(c"thickness", 4.5), 1., 48.));
        return;
    }
    design.draw_top(s, design.grip);
    if r.wall {
        return;
    }
    if design.low != 0. {
        rail_crossbar(s, r, design.low, [2.5, 1.5], design.hand);
    }
    design.draw_posts(s);
    if matches!(
        design.style.to_bytes(),
        b"cable" | b"middle" | b"horizontal"
    ) {
        design.draw_bars(s);
    }
    design.draw_balusters(s);
}

/// Draws every rail as a solid. Guards around a stairwell can be hidden
/// together with their stair.
fn render_rails<'a>(s: &mut SceneSink<'a>, rails: &Rails<'a>) {
    let plan = s.plan();
    s.with_section(true, |s| {
        for &piece in rails.pieces() {
            // Only the guards of a well are marked, and a stair owns them.
            if !piece.run().guard || shown(plan, c"stairs", piece.owner, c"stairs") {
                rail_model(s, piece);
            }
        }
    });
}

/// The finishes and the sizes of one stair.
struct StairModel<'a> {
    stair: PlanRef<'a>,
    wood: u32,
    riser: u32,
    trim: u32,
    carpet: u32,
    /// The level that the stair stands on.
    base: f64,
    thick: f64,
    nose: f64,
    width: f64,
    runner: f64,
    spiral: bool,
    /// Whether there is a board between two treads.
    solid: bool,
    /// Whether the space under the stair is closed off.
    closed: bool,
}

/// The middle of one tread, with the directions along and across it.
#[derive(Clone, Copy)]
struct TreadAxis {
    a: V,
    b: V,
    travel: V,
    across: V,
}

impl TreadAxis {
    fn new(t: &StairStep<'_>) -> Self {
        let a = mul(add(t.front[0], t.front[1]), 0.5);
        let b = mul(add(t.back[0], t.back[1]), 0.5);
        Self {
            a,
            b,
            travel: unit(sub(b, a)),
            across: unit(sub(t.front[1], t.front[0])),
        }
    }
}

impl<'a> StairModel<'a> {
    fn new(s: &mut SceneSink<'a>, stair: PlanRef<'a>, base: f64) -> Self {
        let ramp = stair.is(c"type", c"ramp");
        // The name for all treads or risers backs the name of a single one.
        let treads = s.finish(stair, c"treads", if ramp { 11381413 } else { 12093530 });
        let wood = s.finish(stair, c"tread", treads);
        let risers = s.finish(stair, c"risers", 16117732);
        let riser = s.finish(stair, c"riser", risers);
        let trim = s.finish(stair, c"stringer", 16118763);
        let carpet = s.finish(stair, c"runner", 10065292);
        let width = stair.num(c"width");
        Self {
            stair,
            wood,
            riser,
            trim,
            carpet,
            base,
            thick: clamp(stair.number(c"treadThickness", 1.), 0.125, 8.),
            nose: clamp(stair.num(c"nosing"), 0., 3.),
            width,
            runner: clamp(stair.num(c"runnerWidth"), 0., width),
            spiral: stair.is(c"type", c"spiral"),
            solid: !stair.flag(c"openRisers"),
            closed: !stair.option(c"openUnderneath", true),
        }
    }

    /// Draw one tread, landing or ramp, and the parts that carry it.
    fn draw(&self, s: &mut SceneSink<'_>, t: &StairStep<'_>) {
        let axis = TreadAxis::new(t);
        if t.ramp {
            let tops = [t.top - t.step, t.top];
            pitched_beam(s, [axis.a, axis.b], tops, self.width, 4., self.wood);
        } else {
            let depth = if t.landing { 6. } else { self.thick };
            s.flat_slab(t.points, t.top, depth, self.wood);
            if !t.landing {
                self.draw_step(s, t, axis.travel);
            }
            if self.solid && self.runner > 0.01 && !self.spiral {
                self.draw_runner(s, t, axis);
            }
        }
        if self.spiral {
            return;
        }
        if t.landing {
            self.draw_landing_support(s, t);
        } else {
            self.draw_stringers(s, t, axis);
        }
    }

    /// Draw the front edge of a tread, which hangs over the one below.
    fn draw_nose(&self, s: &mut SceneSink<'_>, [a, b]: [V; 2], travel: V, z: f64) {
        if self.nose <= 0.01 {
            return;
        }
        let offset = mul(travel, -self.nose);
        let q = [a, b, add(b, offset), add(a, offset)];
        s.block(q, z - self.thick, z, self.wood, self.wood);
    }

    /// Draw the nose and riser of a tread, and of the floor above the last.
    fn draw_step(&self, s: &mut SceneSink<'_>, t: &StairStep<'_>, travel: V) {
        let (z, h, thick) = (t.top, t.step, self.thick);
        self.draw_nose(s, t.front, travel, z);
        if self.solid {
            s.beam(t.front[0], t.front[1], 0.75, z - h, z - thick, self.riser);
        }
        if !t.last && !t.last_step {
            return;
        }
        if !t.last || self.stair.option(c"nosingAtTop", true) {
            self.draw_nose(s, t.back, travel, z + h);
        }
        if self.solid && (!t.last || self.stair.option(c"riserAtTop", true)) {
            s.beam(t.back[0], t.back[1], 0.75, z, (z + h) - thick, self.riser);
        }
    }

    fn draw_runner(&self, s: &mut SceneSink<'_>, t: &StairStep<'_>, axis: TreadAxis) {
        let (z, runner, carpet) = (t.top, self.runner, self.carpet);
        if t.landing {
            let mut inset = [V::default(); 32];
            let margin = fmax(0., (self.width - runner) * 0.5);
            // The helper refuses rings that do not fit the buffer.
            if offset_outline(t.points, margin, &mut inset) {
                s.flat_slab(&inset[..t.points.len()], z + 0.25, 0.25, carpet);
            }
            return;
        }
        let edge = add(axis.a, mul(axis.travel, -self.nose));
        let face = if self.stair.option(c"runnerTucked", true) {
            axis.a
        } else {
            edge
        };
        s.beam(edge, axis.b, runner, z, z + 0.25, carpet);
        let side = mul(axis.across, runner * 0.5);
        let center = sub(face, mul(axis.travel, 0.5));
        let (a, b) = (sub(center, side), add(center, side));
        s.beam(a, b, 0.25, z - t.step, z + 0.25, carpet);
    }

    /// Draw the posts of a separate landing, and any walls below it.
    fn draw_landing_support(&self, s: &mut SceneSink<'_>, t: &StairStep<'_>) {
        let under = t.top - 6.;
        if self.stair.is(c"type", c"landing") {
            let (center, rotation) = (self.stair.xy(), self.stair.num(c"rotation"));
            for &p in t.points {
                let at = add(p, mul(unit(sub(center, p)), 3.));
                let q = footprint_points(at, rotation, 3.5, 3.5);
                s.block(q, self.base, under, self.trim, self.trim);
            }
        }
        if self.closed {
            for (i, &p) in t.points.iter().enumerate() {
                let next = t.points[(i + 1) % t.points.len()];
                s.beam(p, next, 1., self.base, under, self.trim);
            }
        }
    }

    /// Draw the boards that carry a tread at each side, or in the middle.
    fn draw_stringers(&self, s: &mut SceneSink<'_>, t: &StairStep<'_>, axis: TreadAxis) {
        let (z, h, thick, trim) = (t.top, t.step, self.thick, self.trim);
        let stair = self.stair;
        let center = t.flight != 0 && stair.is(c"stringers", c"center");
        let open = t.flight != 0 && stair.is(c"stringers", c"open");
        let above = stair.number(c"stringerAbove", 2.);
        let below = stair.number(c"stringerBelow", 11.);
        if center {
            let tops = [z - h - thick, z - thick];
            pitched_beam(s, [axis.a, axis.b], tops, 3.5, below, trim);
        }
        let departure = if t.ramp { z - h } else { z };
        let arrival = departure + h;
        for (side, sign) in [(0, 1.), (1, -1.)] {
            let (start, end) = (t.front[side], t.back[side]);
            if dist(start, end) < 0.01 {
                continue;
            }
            let inward = mul(axis.across, sign);
            if open {
                let x = add(start, inward);
                let y = add(end, inward);
                let depth = fmax(2., below - h);
                s.quad(
                    xyz(x, z - thick),
                    xyz(y, z - thick),
                    xyz(y, z - thick - depth),
                    xyz(x, z - thick - below),
                    trim,
                );
                let tops = [z - thick - h, z - thick];
                pitched_beam(s, [x, y], tops, 1.5, depth, trim);
                s.beam(x, y, 1.5, z - h - thick, z - thick, trim);
            } else if !center {
                let tops = [departure + above, arrival + above];
                pitched_beam(s, [start, end], tops, 1.5, above + below, trim);
            }
            if self.closed {
                let inset = mul(inward, stair.num(c"skirtInset"));
                let (start, end) = (add(start, inset), add(end, inset));
                s.quad(
                    xyz(start, self.base),
                    xyz(end, self.base),
                    xyz(end, arrival - thick),
                    xyz(start, departure - thick),
                    trim,
                );
            }
        }
    }
}

/// Draws one stair with its rails.
fn stair_model<'a>(s: &mut SceneSink<'a>, stair: PlanRef<'a>, base: f64) {
    let plan = s.plan();
    let model = StairModel::new(s, stair, base);
    let layout = visit_stair(plan, stair, |step| model.draw(s, &step));
    let mut rails = Rails::default();
    rails.stair(plan, stair);
    render_rails(s, &rails);
    if model.spiral {
        let radius = stair.number(c"innerRadius", 2.25);
        let pole = regular_polygon::<24>(stair.xy(), radius);
        s.flat_slab(&pole, layout.base + layout.rise, layout.rise, 6908262);
    }
}

/// Draws each leaf of a gate, with a brace, an infill and a latch.
fn deck_gate<'a>(s: &mut SceneSink<'a>, owner: PlanRef<'a>, part: &DeckPart, frame: u32) {
    let (leaves, n) = gate_openings(&part.q);
    let style = owner.field(c"deckRail").text(c"style");
    let infill = if style == c"glass" {
        c"balusters"
    } else {
        style
    };
    let top = part.z;
    let base = top - part.depth;
    for &(a, b) in &leaves[..n] {
        let u = unit(sub(b, a));
        let left = add(a, mul(u, 3.5));
        let right = sub(b, mul(u, 3.5));
        s.beam(a, left, 3.5, base, top, frame);
        s.beam(b, right, 3.5, base, top, frame);
        s.beam(left, right, 3.5, top - 3.5, top, frame);
        s.beam(left, right, 3.5, base, base + 3.5, frame);
        pitched_beam(s, [left, right], [base + 5.5, top - 3.5], 3.5, 3., frame);
        deck_infill(s, owner, [left, right], [base, top], infill);
        let latch = [2.75, 1.25].map(|x| sub(b, mul(u, x)));
        s.beam(latch[0], latch[1], 4.25, top - 9., top - 6., 3420979);
    }
}

/// A stringer has a sloping lower edge and level seats under the treads.
/// Clip the body at grade so the foot rests on the landing.
fn deck_stringer(s: &mut SceneSink<'_>, part: &DeckPart, grade: f64, wood: u32) {
    let q = part.q;
    let a = mul(add(q[0], q[3]), 0.5);
    let b = mul(add(q[1], q[2]), 0.5);
    let u = unit(sub(b, a));
    let n = clamp(round(part.length / 11.), 1., 512.) as i32;
    let rise = (-part.slope) / f64::from(n);
    let h = part.z - grade;
    if rise <= 0.01 || h <= 0. {
        return;
    }
    let len = (h * 11.) / rise;
    let low = fmax(0., ((h - part.depth) * 11.) / rise);
    let mid = add(a, mul(u, low));
    let end = add(a, mul(u, len));
    let depth = fmin(part.depth, h);
    pitched_beam(s, [a, mid], [part.z, grade + depth], 1.5, depth, wood);
    let foot = [grade + depth, grade];
    tapered_beam(s, [mid, end], foot, 1.5, [depth, 0.], wood);
    for i in 0..n {
        let top = part.z - f64::from(i) * rise;
        let start = add(a, mul(u, f64::from(11 * i)));
        let seat = [start, add(start, mul(u, 11.))];
        tapered_beam(s, seat, [top, top], 1.5, [0., rise], wood);
    }
}

/// The finishes that the parts of one deck share.
#[derive(Clone, Copy)]
struct DeckColors {
    wood: u32,
    trim: u32,
    surface: u32,
    concrete: u32,
}

impl DeckColors {
    fn new<'a>(s: &mut SceneSink<'a>, d: &DeckLayout<'a>) -> Self {
        let (owner, slab) = (d.owner, d.deck.slab);
        let wood = s.surface(owner, c"framing", c"lumber-treated", 12031080);
        let trim = s.surface(owner, c"trim", c"trim-white", 16052712);
        // Only a deck with boards or a slab has a surface of its own.
        let surface = if d.slot.is_empty() {
            trim
        } else {
            let fallback = if slab { 11973549 } else { 11964002 };
            s.surface(owner, d.slot, d.material, fallback)
        };
        let concrete = if slab && !d.deck.patio {
            s.surface(owner, c"slab", c"concrete", 11315615)
        } else {
            s.named_color(c"concrete", 11315615)
        };
        Self {
            wood,
            trim,
            surface,
            concrete,
        }
    }
}

/// Draws a board, post or block of a deck, level or on a slope.
fn deck_solid(s: &mut SceneSink<'_>, part: &DeckPart, rgb: u32) {
    let (q, top, depth) = (part.q, part.z, part.depth);
    if fabs(part.slope) > 0.001 {
        let a = mul(add(q[0], q[3]), 0.5);
        let b = mul(add(q[1], q[2]), 0.5);
        let width = dist(q[0], q[3]);
        pitched_beam(s, [a, b], [top, top + part.slope], width, depth, rgb);
    } else {
        s.block(q, top - depth, top, rgb, rgb);
    }
}

/// Draws one part of a deck. A framing view leaves out the finished parts.
fn deck_part<'a>(s: &mut SceneSink<'a>, d: &DeckLayout<'a>, colors: DeckColors, part: &DeckPart) {
    let DeckColors {
        wood,
        trim,
        surface,
        concrete,
    } = colors;
    let (owner, framing) = (d.owner, s.framing());
    let (q, top, depth) = (part.q, part.z, part.depth);
    if part.type_ == DK_JOINT || depth <= 0. {
        return;
    }
    let rgb = match part.type_ {
        DK_PLANK | DK_BORDER | DK_STEP | DK_STEP_BLOCK | DK_PAD | DK_GATE | DK_SKIRT if framing => {
            return;
        }
        DK_PLANK | DK_BORDER | DK_STEP => surface,
        DK_STEP_BLOCK | DK_PAD => concrete,
        DK_STRINGER => {
            deck_stringer(s, part, d.deck.grade, wood);
            return;
        }
        DK_RIM => {
            if !framing {
                let off = mul(unit(sub(q[0], q[3])), 0.375);
                let fascia = s.surface(owner, c"fascia", d.material, surface);
                let (a, b) = (add(q[0], off), add(q[1], off));
                s.beam(a, b, 0.75, top - depth - 0.5, top, fascia);
            }
            wood
        }
        DK_GATE => {
            let style = owner.field(c"deckRail").text(c"style");
            let frame = s.surface(owner, c"railing", rail_finish_name(owner, style), trim);
            deck_gate(s, owner, part, frame);
            return;
        }
        DK_SKIRT => {
            let name = if d.deck.porch {
                c"trim-white"
            } else {
                c"lumber-treated"
            };
            s.surface(owner, c"skirt", name, trim)
        }
        DK_LINTEL => s.finish(owner, c"beam", trim),
        DK_COLUMN => s.finish(owner, c"posts", trim),
        DK_FOOT => {
            let center = mul(add(q[0], q[2]), 0.5);
            s.flat_slab(&regular_polygon::<20>(center, 8.), top, depth, concrete);
            return;
        }
        DK_BEAM => {
            let plies = d.deck.plies;
            for j in 0..plies {
                let t = (f64::from(j) + 0.5) / f64::from(plies);
                let start = add(q[0], mul(sub(q[3], q[0]), t));
                let end = add(start, sub(q[1], q[0]));
                s.beam(start, end, 1.49, top - depth, top, wood);
            }
            return;
        }
        _ => wood,
    };
    deck_solid(s, part, rgb);
}

/// Draws a deck, a porch, a patio or the rail of a deck wall.
fn deck_model<'a>(s: &mut SceneSink<'a>, d: &DeckLayout<'a>) {
    s.with_section(true, |s| {
        let colors = DeckColors::new(s, d);
        let deck = &d.deck;
        if deck.slab && d.outline.len() >= 3 && !s.framing() {
            let depth = if deck.patio {
                deck.thickness
            } else {
                let base = deck.thickness - 0.5;
                s.flat_slab(&d.outline, deck.top - 0.5, base, colors.concrete);
                0.5
            };
            s.flat_slab(&d.outline, deck.top, depth, colors.surface);
        }
        for part in &d.parts {
            deck_part(s, d, colors, part);
        }
        if !s.framing() {
            render_rails(s, &d.rails);
        }
    });
}

// Trim stops at the precise crossing of two slopes. A quad with
// reversed top and bottom at one end would leave a bow-tie shaped gap.
fn closure_panel(s: &mut SceneSink<'_>, [a, b]: [V; 2], low: [f64; 2], high: [f64; 2], color: u32) {
    let d = [high[0] - low[0], high[1] - low[1]];
    if d[0].max(d[1]) < 0.001 {
        return;
    }
    let start = xyz(a, low[0]);
    let end = xyz(b, low[1]);
    if d[0].min(d[1]) >= 0. {
        s.quad(start, end, xyz(b, high[1]), xyz(a, high[0]), color);
    } else {
        let t = d[0] / (d[0] - d[1]);
        let meet = xyz(add(a, mul(sub(b, a), t)), low[0] + t * (low[1] - low[0]));
        if d[0] > 0. {
            s.triangle(start, meet, xyz(a, high[0]), color);
        } else {
            s.triangle(meet, end, xyz(b, high[1]), color);
        }
    }
}

/// Draws one roof plane with its openings cut out.
fn roof_model<'a>(s: &mut SceneSink<'a>, roof: PlanRef<'a>, base: f64) {
    let ring = ring_vec(roof.field(c"outline"));
    let rgb = s.named_finish(roof, c"surface", roof.text(c"material"), 6510161);
    let cuts = s.roof_cuts(roof);
    let profile = SheetProfile::new(&ring).openings(ring_list(&cuts).children());
    let top = base + roof.num(c"height");
    s.sheet(&profile, top, roof.number(c"thickness", 4.), roof, rgb);
    if !roof.has(c"porchRoom") || s.framing() {
        return;
    }
    // A manual shed and a trimmed house roof need a vertical return
    // wherever their common edge is at two different elevations.
    let plan = s.plan();
    let color = s.named_finish(
        roof,
        c"fascia",
        plan.settings().text(c"roofFasciaMaterial"),
        16118764,
    );
    let bounds = ring_bounds(&ring);
    for other in plan.field(c"roofPlanes").children() {
        if other.same_node(roof)
            || !other.is(c"levelId", roof.text(c"levelId"))
            || other.has(c"dormerId")
            || !shown(plan, c"roofPlanes", other, c"roof")
        {
            continue;
        }
        let outline = other.field(c"outline");
        let rect = ring_bounds(&ring_vec(outline));
        if rect.hi.x < bounds.lo.x - 0.01
            || rect.lo.x > bounds.hi.x + 0.01
            || rect.hi.y < bounds.lo.y - 0.01
            || rect.lo.y > bounds.hi.y + 0.01
        {
            continue;
        }
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let axis = unit(sub(b, a));
            for span in ring_intervals(outline, a, axis, 0., dist(a, b), 128) {
                let ends = [span.lo, span.hi].map(|t| add(a, mul(axis, t)));
                let mid = mul(add(ends[0], ends[1]), 0.5);
                if !inside_ring(outline, sub(mid, mul(perp(axis), 0.01)))
                    || inside_ring(outline, add(mid, mul(perp(axis), 0.01)))
                        && !plane_openings(other)
                            .children()
                            .any(|r| inside_ring(r, mid))
                {
                    continue;
                }
                for (lower, upper) in [(roof, other), (other, roof)] {
                    let base = ends.map(|p| roof_elevation(lower, p));
                    let cap = ends.map(|p| roof_elevation(upper, p) - upper.num(c"thickness"));
                    closure_panel(s, ends, base, cap, color);
                }
            }
        }
    }
}

/// Draws a structural beam, one board at a time when it is built up.
fn beam_model<'a>(s: &mut SceneSink<'a>, row: PlanRef<'a>, level: PlanRef<'a>, f: FaceView<'_>) {
    let top = level.num(c"elevation") + beam_elevation(s.lookup(), level, f, row);
    let wrap = row.is(c"material", c"drywall") && !s.framing();
    let boards = if wrap || nominal_beam_size(row) == 0 {
        1
    } else {
        clamp(round(row.num(c"plies")), 1., 8.) as i32
    };
    let normal = perp(unit(row.direction()));
    let width = row.num(c"width") / f64::from(boards);
    let (name, fallback) = if wrap {
        (c"paint-ceiling", 16776437)
    } else {
        (c"lumber-spf", 13939330)
    };
    let rgb = s.named_finish(row, c"body", name, fallback);
    for k in 0..boards {
        let offset = (f64::from(k) + 0.5) - f64::from(boards) * 0.5;
        let shift = mul(normal, width * offset);
        let [a, b] = [c"a", c"b"].map(|end| add(row.point(end), shift));
        s.beam(a, b, width, top - row.num(c"depth"), top, rgb);
    }
}

/// Draws the roofs, decks, beams, pipes and stairs of one level.
fn extras<'a>(s: &mut SceneSink<'a>, level: PlanRef<'a>, graph: FaceView<'_>) {
    let plan = s.plan();
    let base = level.num(c"elevation");
    for (collection, layer) in [
        (c"roofPlanes", c"roof"),
        (c"decks", c"decks"),
        (c"beams", c"beams"),
        (c"mepRuns", c"plumbing"),
        (c"stairs", c"stairs"),
    ] {
        let roofs = collection == c"roofPlanes";
        let structure = collection == c"decks" || collection == c"beams";
        if (s.omits_roofs() && roofs) || (s.framing() && !structure) {
            continue;
        }
        // Pipes and ducts are hollow, so a section leaves them open.
        s.set_section(collection != c"mepRuns");
        for item in plan.field(collection).children() {
            let duct = item
                .text(c"kind")
                .to_bytes()
                .windows(4)
                .any(|part| part == b"duct");
            let layer = if duct { c"hvac" } else { layer };
            if !shown(plan, collection, item, layer) || !item.is(c"levelId", level.id()) {
                continue;
            }
            s.part(item, layer);
            match collection.to_bytes() {
                b"roofPlanes" => roof_model(s, item, base),
                b"decks" => {
                    let library = s.active_lookup().library;
                    let deck = deck_shape(library, plan, item, None, -1, false);
                    deck_model(s, &deck);
                }
                b"beams" => beam_model(s, item, level, graph),
                b"mepRuns" => s.run(item),
                _ => stair_model(s, item, base),
            }
        }
    }
    s.set_section(false);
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

/// # Safety
/// The room is null or a live detected room. The two outputs are writable,
/// aligned, and not part of the room.
#[no_mangle]
pub unsafe extern "C" fn span_axis(room: *mut Room, axis: V, lo: *mut f64, hi: *mut f64) {
    if lo.is_null() || hi.is_null() {
        return;
    }
    // SAFETY: a detected room owns one point per corner.
    let ring = unsafe { room.as_ref().map_or(&[][..], |room| room_corners(room)) };
    let (low, high) = axis_span(ring, axis);
    // SAFETY: both outputs were checked, and each receives one value.
    unsafe {
        lo.write(low);
        hi.write(high);
    }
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

pub(crate) fn shed_axis(edge: &std::ffi::CStr, automatic: V) -> V {
    match edge.to_bytes() {
        b"top" => v(0., 1.),
        b"bottom" => v(0., -1.),
        b"left" => v(1., 0.),
        b"right" => v(-1., 0.),
        _ => automatic,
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
    let automatic = if (high > low + 0.01) != spec.flag(c"flip") {
        mul(axis, -1.)
    } else {
        axis
    };
    shed_axis(spec.text(c"lowEdge"), automatic)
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
    // SAFETY: the caller keeps the room and its graph live for this call.
    let Some(room) = (unsafe { r.as_ref() }) else {
        return v(0., 1.);
    };
    // SAFETY: the graph, the ceiling and the room's own arrays stay readable.
    let (faces, spec, corners, sides) = unsafe {
        (
            FaceView::from_raw(f),
            PlanRef::from_raw(c),
            room_corners(room),
            view(room.edges, room.n),
        )
    };
    let boundary = sides
        .iter()
        .filter_map(|&k| faces.edges().get(usize::try_from(k).ok()? / 2));
    // SAFETY: every stretch of a live graph names a readable wall.
    slope_axis(corners, spec, vault, boundary, |wall| {
        unsafe { PlanRef::from_raw(wall) }.num(c"thickness")
    })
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
    // SAFETY: the caller keeps the detected rooms readable for this call.
    let graph = unsafe { FaceView::from_raw(faces) };
    let Some(room) = graph.room(graph.room_at(pos)) else {
        return 0.;
    };
    // SAFETY: the library, drawing, level and room tag are only read here.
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
            && !plane_openings(plane)
                .children()
                .any(|hole| inside_ring(hole, pos))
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
    let porch = vault && room_use(lookup.loaded, plan, tag) == c"porch";
    if cathedral || vault {
        let follow =
            cathedral && spec.option(c"followRoof", true) || porch && spec.flag(c"followRoof");
        let roof = if porch && !follow {
            f64::INFINITY
        } else if porch {
            roof_limit(plan, level, pos, false) - spec.number(c"finish", 0.5).max(0.01) - 0.125
        } else {
            roof_limit(plan, level, pos, follow)
        };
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
    let ceiling = fmin(z, cap)
        - if porch {
            0.
        } else {
            fmax(0., spec.number(c"finish", 0.5) - 0.5)
        };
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
    // SAFETY: the caller keeps all three readable for this calculation.
    let (lookup, level, graph) = unsafe {
        (
            SurfaceLookup::read(lib, p),
            PlanRef::from_raw(level),
            FaceView::from_raw(faces),
        )
    };
    let heights = room_heights(lookup, level, graph, pos);
    if !floor.is_null() {
        // SAFETY: a non-null output has room for one height.
        unsafe { floor.write(heights.floor) };
    }
    heights.ceiling
}

/// # Safety
/// The room is null or a live detected room, and `q` is null or points to
/// `n` readable points.
#[no_mangle]
pub unsafe extern "C" fn overlaps_room(room: *mut Room, q: *mut V, n: i32) -> bool {
    // SAFETY: the caller supplies a live room and `n` outline points.
    unsafe {
        room.as_ref()
            .is_some_and(|room| rings_overlap(room.label, room_corners(room), view(q, n)))
    }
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

/// Openings in a ceiling: the ones the caller found, then outlines added
/// while the ceiling is worked out. Outlines are numbered in that order,
/// starting at one.
struct CeilingCuts<'h> {
    holes: PlanRef<'h>,
    rings: Vec<Vec<V>>,
}

impl<'h> CeilingCuts<'h> {
    fn new(holes: PlanRef<'h>) -> Self {
        Self {
            holes,
            rings: Vec::new(),
        }
    }

    fn push(&mut self, ring: Vec<V>) -> i32 {
        self.rings.push(ring);
        self.holes.count() + self.rings.len() as i32
    }

    fn profile<'r>(&'r self, outline: &'r [V]) -> SheetProfile<'r> {
        let mut profile = SheetProfile::new(outline).openings(self.holes.children());
        for ring in &self.rings {
            profile.cut(ring);
        }
        profile
    }
}

/// Area of a ring without its openings, or -1 when none of them count.
fn opened_area(ring: &[V], holes: PlanRef<'_>) -> f64 {
    SheetProfile::new(ring)
        .openings(holes.children())
        .sweep(None, &mut |_| {})
}

/// Draws a level sheet of ceiling with the caller's openings cut out.
fn ceiling_sheet(
    s: &mut SceneSink<'_>,
    ring: &[V],
    top: f64,
    depth: f64,
    rgb: u32,
    holes: PlanRef<'_>,
) {
    let profile = SheetProfile::new(ring).openings(holes.children());
    s.flat_sheet(&profile, top, depth, rgb);
}

/// Adds one height plane, limited to `ring` when there is one.
fn add_zone(
    e: &mut Envelope<'_>,
    zones: &mut CeilingCuts<'_>,
    ring: Option<Vec<V>>,
    height: f64,
    gradient: V,
) {
    if e.full() {
        return;
    }
    let zone = ring.map_or(0, |ring| zones.push(ring));
    e.planes.push(HeightPlane {
        slope: gradient,
        offset: height,
        zone,
    });
}

/// The ceiling of one room that steps up in a tray or has a grid of beams.
#[derive(Clone, Copy)]
struct DetailedCeiling<'r, 'c> {
    ring: &'r [V],
    spec: PlanRef<'c>,
    holes: PlanRef<'r>,
    tray: bool,
    /// Width of the band around a tray, or of each beam.
    width: f64,
    /// Height of the step, or depth of each beam.
    rise: f64,
}

impl<'r, 'c> DetailedCeiling<'r, 'c> {
    fn new(ring: &'r [V], spec: PlanRef<'c>, holes: PlanRef<'r>) -> Self {
        let tray = spec.is(c"type", c"tray");
        let (width, rise) = if tray {
            (
                spec.number(c"trayInset", 18.),
                spec.number(c"trayRise", 12.),
            )
        } else {
            (spec.number(c"beamWidth", 6.), spec.number(c"beamDepth", 6.))
        };
        Self {
            ring,
            spec,
            holes,
            tray,
            width: clamp(width, 0.1, 1200.),
            rise: clamp(rise, 0.1, 1200.),
        }
    }

    /// The outline moved in by `inset`, unless the room is too small.
    fn inset(&self, inset: f64) -> Option<Vec<V>> {
        let mut out = vec![V::default(); self.ring.len()];
        offset_outline(self.ring, inset, &mut out).then_some(out)
    }

    /// The upper edge of a tray with sloping sides.
    fn sloped_center(&self) -> Option<Vec<V>> {
        (self.tray && self.spec.is(c"traySides", c"sloped"))
            .then(|| self.inset(self.width + self.rise))
            .flatten()
    }

    /// Visit each beam inside the border, first one way and then across.
    fn beams(&self, outline: &[V], mut beam: impl FnMut(bool, &[V])) {
        let cap = self.ring.len() * 2 + 8;
        let mut a = vec![V::default(); cap];
        let mut b = vec![V::default(); cap];
        let mut axis = ceiling_axis(self.ring, self.spec);
        let spacing = clamp(self.spec.number(c"cofferSpacing", 48.), 4., 1200.);
        let half = self.width / 2.;
        for across in [false, true] {
            let (lo, hi) = axis_span(self.ring, axis);
            let divisions = clamp(round((hi - lo) / spacing), 1., 40.) as i32;
            for j in 1..divisions {
                let x = lo + ((hi - lo) * f64::from(j)) / f64::from(divisions);
                let n = clip_into(outline, axis, x - half, &mut a);
                let n = clip_into(&a[..n], mul(axis, -1.), (-x) - half, &mut b);
                if n >= 3 {
                    beam(across, &b[..n]);
                }
            }
            axis = perp(axis);
        }
    }

    /// Add the extra board, crown and beams to a room measured so far.
    fn measure(&self, measure: &mut RoomMeasure) {
        if measure.ceiling <= 0. {
            return;
        }
        let Some(band) = self.inset(self.width) else {
            return;
        };
        let mut perimeter = 0.;
        for (k, &p) in band.iter().enumerate() {
            perimeter += dist(p, band[(k + 1) % band.len()]);
        }
        if !self.tray {
            let mut grid = 0.;
            self.beams(&band, |_, ring| {
                grid += fmax(0., opened_area(ring, self.holes)) / self.width;
            });
            measure.board += self.rise * (perimeter + 2. * grid);
            measure.beams = grid + perimeter;
        } else if let Some(center) = self.sloped_center() {
            let area = fabs(outline_area(&band)) - fabs(outline_area(&center));
            measure.board += fmax(0., area) * (sqrt(2.) - 1.);
        } else {
            measure.board += perimeter * self.rise;
            if self.spec.flag(c"trayCrown") {
                measure.crown = perimeter;
            }
        }
    }

    /// Draw the ceiling at `z`. A tray rises above it, unless a floor
    /// `under` which it lies leaves no space.
    fn draw(&self, s: &mut SceneSink<'_>, z: f64, thick: f64, under: bool, rgb: u32) {
        let &Self {
            ring,
            spec,
            holes,
            tray,
            rise,
            ..
        } = self;
        let Some(band) = self.inset(self.width) else {
            ceiling_sheet(s, ring, z + thick, thick, rgb, holes);
            return;
        };
        let recessed = tray && spec.option(c"trayRecess", true) && !under;
        let top = z + if recessed { rise } else { 0. };
        let lower = top - rise;
        let center = self.sloped_center().unwrap_or_else(|| band.clone());
        let mut border = CeilingCuts::new(holes);
        border.push(band.clone());
        let (edge, depth) = if tray {
            (lower + thick, thick)
        } else {
            (top, rise)
        };
        s.flat_sheet(&border.profile(ring), edge, depth, rgb);
        if tray {
            let n = band.len();
            for i in 0..n {
                let j = (i + 1) % n;
                s.quad(
                    xyz(band[i], lower),
                    xyz(band[j], lower),
                    xyz(center[j], top),
                    xyz(center[i], top),
                    rgb,
                );
                if spec.flag(c"trayCrown") {
                    s.beam(center[i], center[j], 2., top - 3., top, rgb);
                }
            }
        }
        ceiling_sheet(s, &center, top + thick, thick, rgb, holes);
        if tray {
            return;
        }
        let mut cuts = CeilingCuts::new(holes);
        self.beams(&band, |across, beam| {
            if across {
                s.flat_sheet(&cuts.profile(beam), top, rise, rgb);
            } else {
                ceiling_sheet(s, beam, top, rise, rgb, holes);
                if beam.len() < 256 {
                    cuts.push(beam.to_vec());
                }
            }
        });
    }
}

/// The rooms of one level, with everything that limits their ceilings.
#[derive(Clone, Copy)]
struct CeilingLevel<'r, 'a> {
    plan: PlanRef<'a>,
    profiles: RoomProfiles<'a>,
    level: PlanRef<'a>,
    next: PlanRef<'a>,
    graph: FaceView<'r>,
    /// The rooms of the next level, when the caller needs its floors.
    upper: Option<FaceView<'r>>,
}

/// What to do with a ceiling. Any part can be left out.
#[derive(Default)]
struct CeilingOutput<'t, 'a> {
    /// Records the ceiling finish, and draws the ceiling if `emit` is set.
    sink: Option<&'t mut SceneSink<'a>>,
    emit: bool,
    /// Collects the walls that a sloping ceiling raises.
    rises: Option<&'t mut Vec<Rise>>,
    measure: Option<&'t mut RoomMeasure>,
}

/// A ceiling that slopes, in one direction or from both sides.
fn sloping_ceiling(spec: PlanRef<'_>) -> bool {
    matches!(spec.text(c"type").to_bytes(), b"cathedral" | b"vaulted")
}

impl<'r, 'a> CeilingLevel<'r, 'a> {
    fn new(
        lookup: SurfaceLookup<'a>,
        index: i32,
        graph: FaceView<'r>,
        upper: Option<FaceView<'r>>,
    ) -> Self {
        let levels = lookup.plan.field(c"levels");
        Self {
            plan: lookup.plan,
            profiles: room_profiles(lookup),
            level: levels.at(index),
            next: levels.at(index.saturating_add(1)),
            graph,
            upper,
        }
    }

    fn tag(&self, room: &Room) -> PlanRef<'a> {
        room_tag(self.plan, room)
    }

    fn base(&self) -> f64 {
        self.level.num(c"elevation")
    }

    /// Lower the ceiling under every floor of the level above.
    fn add_floors(
        &self,
        e: &mut Envelope<'_>,
        zones: &mut CeilingCuts<'_>,
        room: &Room,
        ring: &[V],
    ) {
        let Some(upper) = self.upper else { return };
        let underside = self.next.num(c"elevation") - self.next.num(c"floorThickness");
        for (found, i) in upper.rooms().iter().zip(0..) {
            if e.full() {
                break;
            }
            let tag = self.tag(found);
            let corners = upper.corners(i);
            if self.profiles.kind(tag) == c"open-below" || !rings_overlap(room.label, ring, corners)
            {
                continue;
            }
            let height = underside + floor_adjustment(tag);
            add_zone(e, zones, Some(corners.to_vec()), height, v(0., 0.));
            e.low = fmin(e.low, height);
        }
    }

    /// Keep a sloping ceiling under the roof planes over the room.
    fn add_roofs(
        &self,
        e: &mut Envelope<'_>,
        zones: &mut CeilingCuts<'_>,
        room: &Room,
        ring: &[V],
        shed: Option<f64>,
    ) {
        for roof in self.plan.field(c"roofPlanes").children() {
            let outline = roof.field(c"outline");
            if !roof.is(c"levelId", self.level.id())
                || shed.is_some() && (roof.has(c"dormerId") || roof.has(c"returnOf"))
                || !(3..=2048).contains(&outline.count())
                || !roof.has(c"baseA")
                || !roof.has(c"up")
            {
                continue;
            }
            let q = ring_vec(outline);
            if rings_overlap(room.label, ring, &q) {
                let height = roof_elevation(roof, v(0., 0.)) - roof.num(c"thickness");
                let slope = mul(roof.point(c"up"), roof.num(c"pitch") / 12.);
                add_zone(e, zones, Some(q), height - shed.unwrap_or(0.), slope);
                if shed.is_some() {
                    if let Some(plane) = e.planes.last() {
                        for hole in plane_openings(roof).children().take(128) {
                            let zone = zones.push(ring_vec(hole));
                            e.cutouts.push((plane.zone, zone));
                        }
                    }
                }
            }
            if e.full() {
                break;
            }
        }
    }

    /// Follow the ceiling planes that the drawing places over the room.
    fn add_planes(
        &self,
        e: &mut Envelope<'_>,
        zones: &mut CeilingCuts<'_>,
        room: &Room,
        ring: &[V],
    ) {
        for plane in self.plan.field(c"ceilingPlanes").children() {
            if !plane.is(c"levelId", self.level.id()) {
                continue;
            }
            let (q, grown) = ceiling_reach(plane);
            if !rings_overlap(room.label, ring, &q) {
                continue;
            }
            let slope = mul(unit(plane.point(c"up")), plane.num(c"pitch") / 12.);
            let height = (self.base() + plane.num(c"height")) - dot(slope, q[0]);
            add_zone(e, zones, Some(grown.to_vec()), height, slope);
            if e.full() {
                break;
            }
        }
    }

    /// Slope the ceiling up from the walls at the pitch of the room itself.
    fn add_slopes(&self, e: &mut Envelope<'_>, index: i32, spec: PlanRef<'_>, z: f64) {
        let vault = spec.is(c"type", c"vaulted");
        let axis = room_slope_axis(self.plan, self.graph, index, spec, vault);
        let (start, end) = axis_span(self.graph.corners(index), axis);
        let pitch = clamp(spec.number(c"pitch", 6.), 0., 120.) / 12.;
        e.planes.push(HeightPlane {
            slope: mul(axis, pitch),
            offset: z - pitch * start,
            zone: 0,
        });
        if !vault {
            e.planes.push(HeightPlane {
                slope: mul(axis, -pitch),
                offset: z + pitch * end,
                zone: 0,
            });
        }
    }

    /// Draw the faces of a level ceiling that only a section view shows:
    /// the board itself and the top of the joists above it.
    fn draw_section_faces(
        &self,
        s: &mut SceneSink<'a>,
        ring: &[V],
        [low, z]: [f64; 2],
        thickness: f64,
        rgb: u32,
        zones: &CeilingCuts<'_>,
    ) {
        s.with_cut_only(|s| {
            ceiling_sheet(s, ring, low, thickness, rgb, zones.holes);
            let joist = FramingStock::joist(self.plan, self.level, true).depth();
            if joist > thickness {
                s.flat_sheet(&zones.profile(ring), z + joist, joist - thickness, rgb);
            }
        });
    }

    // A fitted shed can be higher than the house or the porch beam.
    // Close only that space, leaving wall heights and openings untouched.
    fn shed_trim(&self, s: &mut SceneSink<'a>, index: i32, tag: PlanRef<'a>) {
        if s.omits_roofs() || tag.id().is_empty() {
            return;
        }
        let Some(roof) = self.plan.field(c"roofPlanes").children().find(|row| {
            row.is(c"porchRoom", tag.id())
                && row.is(c"levelId", self.level.id())
                && shown(self.plan, c"roofPlanes", *row, c"roof")
        }) else {
            return;
        };
        let ring = self.graph.corners(index);
        let walls = self.plan.field(c"walls");
        let trim = s.named_finish(
            roof,
            c"soffit",
            self.plan.settings().text(c"roofSoffitMaterial"),
            15856105,
        );
        for (j, &side) in self
            .graph
            .boundary_edges(index)
            .iter()
            .enumerate()
            .take(ring.len())
        {
            let Some(e) = side_stretch(self.graph.edges(), side) else {
                continue;
            };
            let wall = walls.resolve_child(e.wall);
            let beam = wall.is(c"kind", c"deck-railing");
            if beam && !wall.field(c"deckRail").option(c"beam", true)
                || matches!(
                    wall.text(c"kind").to_bytes(),
                    b"railing" | b"divider" | b"half"
                )
            {
                continue;
            }
            let a = ring[j];
            let b = ring[(j + 1) % ring.len()];
            let run = dist(a, b);
            if run < 0.001 {
                continue;
            }
            let axis = unit(wall.direction());
            let lower = |p| {
                self.base()
                    + if beam {
                        self.level.num(c"height")
                    } else {
                        wall_height_at(wall, dot(sub(p, wall.point(c"a")), axis))
                    }
            };
            let upper = |p| roof_elevation(roof, p) - roof.num(c"thickness");
            // Restrict trim to the footprint even if the user has since
            // shortened or moved the manual shed in the roof editor.
            let along = unit(sub(b, a));
            for t in ring_intervals(roof.field(c"outline"), a, along, 0., run, 128) {
                let x = add(a, mul(along, t.lo));
                let y = add(a, mul(along, t.hi));
                closure_panel(s, [x, y], [lower(x), lower(y)], [upper(x), upper(y)], trim);
            }
        }
    }

    /// Work out the ceiling of one room, with `holes` cut out of it.
    fn model(&self, index: i32, holes: PlanRef<'_>, out: CeilingOutput<'_, 'a>) {
        let CeilingOutput {
            mut sink,
            emit,
            rises,
            mut measure,
        } = out;
        let Some(room) = self.graph.room(index) else {
            return;
        };
        let ring = self.graph.corners(index);
        let tag = self.tag(room);
        let spec = tag.field(c"ceiling");
        let kind = self.profiles.kind(tag);
        if spec.is(c"type", c"none") || kind == c"exterior" || kind == c"attic" || ring.len() < 3 {
            return;
        }
        let sloping = sloping_ceiling(spec);
        let porch_shed = kind == c"porch" && spec.is(c"type", c"vaulted");
        let base = self.base();
        let z = base + ceiling_for_room(self.plan, self.graph, index, self.level.num(c"height"));
        let thickness = clamp(spec.number(c"finish", 0.5), 0.01, 120.);
        if let Some(measure) = measure.as_deref_mut() {
            let area = opened_area(ring, holes);
            measure.ceiling = if area < 0. { room.area } else { area };
            measure.board = measure.ceiling;
        }
        let rgb = match &mut sink {
            Some(s) if measure.is_none() => s.finish(tag, c"ceiling", 16776437),
            _ => 0,
        };
        // The finish is on record. Only a pass that draws needs the sink now.
        let mut sink = sink.filter(|_| emit);
        let mut e = Envelope {
            holes: holes.count(),
            low: z,
            rises: rises.filter(|_| sloping && (!porch_shed || spec.option(c"adjustWalls", true))),
            shed: None,
            cutouts: Vec::new(),
            ring,
            sides: self.graph.boundary_edges(index),
            edges: self.graph.edges(),
            walls: self.plan.field(c"walls"),
            level: base,
            // Set right before the sweep, the only part that reports facets.
            measure: None,
            planes: Vec::new(),
        };
        let mut zones = CeilingCuts::new(holes);
        self.add_floors(&mut e, &mut zones, room, ring);
        let caps = e.planes.len();
        if let Some(s) = sink.as_deref_mut().filter(|_| !sloping) {
            self.draw_section_faces(s, ring, [e.low, z], thickness, rgb, &zones);
        }
        if let Some(measure) = measure.as_deref_mut() {
            measure.peak = e.low - base;
        }
        if spec.is(c"type", c"tray") || spec.is(c"type", c"coffered") {
            let detail = DetailedCeiling::new(ring, spec, holes);
            if let Some(measure) = measure {
                if detail.tray && spec.option(c"trayRecess", true) && caps == 0 {
                    measure.peak += spec.number(c"trayRise", 12.);
                }
                detail.measure(measure);
            } else if let Some(s) = sink {
                detail.draw(s, e.low, thickness, caps > 0, rgb);
            }
            return;
        }
        if !sloping && e.low >= z - 0.001 {
            if let Some(s) = sink {
                ceiling_sheet(s, ring, z + thickness, thickness, rgb, holes);
            }
            return;
        }
        if porch_shed {
            self.add_slopes(&mut e, index, spec, z);
            if spec.flag(c"followRoof") {
                e.shed = e.planes.pop();
                e.low = base;
                self.add_roofs(&mut e, &mut zones, room, ring, Some(thickness + 0.125));
            }
        } else if sloping {
            self.add_roofs(&mut e, &mut zones, room, ring, None);
            let follow = spec.is(c"type", c"cathedral") && spec.option(c"followRoof", true);
            if follow {
                self.add_planes(&mut e, &mut zones, room, ring);
            }
            if !follow || e.planes.len() == caps {
                self.add_slopes(&mut e, index, spec, z);
            }
        } else {
            add_zone(&mut e, &mut zones, None, z, v(0., 0.));
        }
        let low = if e.shed.is_some() { z } else { e.low };
        if let Some(measure) = measure.as_deref_mut() {
            measure.board = 0.;
        }
        e.measure = measure.as_deref_mut();
        let profile = zones.profile(ring);
        if sweep_envelope(sink.as_deref_mut(), &profile, &mut e, thickness, rgb) < 0. {
            if let Some(s) = sink.as_deref_mut() {
                ceiling_sheet(s, ring, low + thickness, thickness, rgb, holes);
            }
            if let Some(measure) = measure {
                measure.board = measure.ceiling;
            }
        }
        if let Some(s) = sink.filter(|_| porch_shed) {
            self.shed_trim(s, index, tag);
        }
    }
}

/// # Safety
/// The library, plan and detected rooms are null or readable for this call,
/// and the rooms belong to the plan.
#[no_mangle]
pub unsafe extern "C" fn ceiling_peak(
    lib: Library,
    p: *mut Json,
    level: i32,
    rooms: *mut Faces,
    index: i32,
) -> f64 {
    // SAFETY: the trees and the graph are only read during this call.
    let (lookup, graph) = unsafe { (SurfaceLookup::read(lib, p), FaceView::from_raw(rooms)) };
    highest_ceiling(lookup, level, graph, index)
}

/// Height of the highest point of a room's ceiling above its level.
fn highest_ceiling(lookup: SurfaceLookup<'_>, level: i32, graph: FaceView<'_>, index: i32) -> f64 {
    let levels = lookup.plan.field(c"levels");
    if levels.at(level).is_null() || graph.room(index).is_none() {
        return 0.;
    }
    let next = levels.at(level.saturating_add(1));
    let upper = (!next.is_null()).then(|| DetectedFaces::new(lookup.plan, next.id()));
    let mut measure = RoomMeasure::default();
    CeilingLevel::new(lookup, level, graph, upper.as_ref().map(FaceView::detected)).model(
        index,
        PlanRef::empty(),
        CeilingOutput {
            measure: Some(&mut measure),
            ..Default::default()
        },
    );
    measure.peak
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
    let lookup = SurfaceLookup {
        plan,
        library: catalog,
        loaded,
    };
    measured_rooms(lookup, index, graph)
}

/// Adds rings found by another pass to an optional list of openings.
fn extend_rings(list: &mut Option<json::Owned>, extra: Option<json::Owned>) {
    if let Some(extra) = extra {
        list.get_or_insert_with(json::Owned::empty_array)
            .edit()
            .append_rows(extra);
    }
}

fn ring_list(list: &Option<json::Owned>) -> PlanRef<'_> {
    list.as_ref().map_or(PlanRef::empty(), json::Owned::view)
}

/// Opens a ceiling under every room of the next level without a floor.
fn open_to_above(
    above: &mut Option<json::Owned>,
    plan: PlanRef<'_>,
    profiles: RoomProfiles<'_>,
    upper: FaceView<'_>,
) {
    for (room, i) in upper.rooms().iter().zip(0..) {
        if profiles.kind(room_tag(plan, room)) == c"open-below" {
            above
                .get_or_insert_with(json::Owned::empty_array)
                .edit()
                .append_owned(owned_ring(upper.corners(i).iter().copied()));
        }
    }
}

/// Floor and ceiling quantities for every detected room of one level.
fn measured_rooms(lookup: SurfaceLookup<'_>, index: i32, graph: FaceView<'_>) -> Vec<RoomMeasure> {
    if graph.rooms().is_empty() {
        return Vec::new();
    }
    let plan = lookup.plan;
    let levels = plan.field(c"levels");
    let next = levels.at(index.saturating_add(1));
    let found = (!next.is_null()).then(|| DetectedFaces::new(plan, next.id()));
    let upper = found.as_ref().map(FaceView::detected);
    let mut below = floor_stair_cuts(plan, index, None);
    let mut above = floor_stair_cuts(plan, index.saturating_add(1), None);
    let stacks = drawing_chimneys(lookup.library, lookup.loaded, plan);
    let (low, high) = chimneys::floor_cuts(plan, levels.at(index), &stacks);
    extend_rings(&mut below, low);
    extend_rings(&mut above, high);
    let ceilings = CeilingLevel::new(lookup, index, graph, upper);
    if let Some(upper) = upper {
        open_to_above(&mut above, plan, ceilings.profiles, upper);
    }
    let mut measures = vec![RoomMeasure::default(); graph.rooms().len()];
    for ((room, measure), i) in graph.rooms().iter().zip(&mut measures).zip(0..) {
        let points = graph.corners(i);
        if points.len() < 3 {
            continue;
        }
        let area = opened_area(points, ring_list(&below));
        measure.floor = if area >= 0. { area } else { room.area };
        ceilings.model(
            i,
            ring_list(&above),
            CeilingOutput {
                measure: Some(measure),
                ..Default::default()
            },
        );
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
        // SAFETY: the trees and the graph are only read during this call.
        let (lookup, graph) = unsafe {
            (
                SurfaceLookup::read(lib, plan.as_ptr().cast_mut()),
                FaceView::from_raw(f),
            )
        };
        Self::collect(lookup, index, graph)
    }

    fn collect(lookup: SurfaceLookup<'_>, index: i32, graph: FaceView<'_>) -> Self {
        let plan = lookup.plan;
        let sloped: Vec<i32> = (0..)
            .zip(graph.rooms())
            .filter(|(_, room)| sloping_ceiling(room_tag(plan, room).field(c"ceiling")))
            .map(|(i, _)| i)
            .collect();
        let next = plan.field(c"levels").at(index.saturating_add(1));
        // Detect the rooms above only if a sloping ceiling may reach them.
        let upper =
            (!sloped.is_empty() && !next.is_null()).then(|| DetectedFaces::new(plan, next.id()));
        let level = CeilingLevel::new(lookup, index, graph, upper.as_ref().map(FaceView::detected));
        let mut values = Vec::new();
        for i in sloped {
            level.model(
                i,
                PlanRef::empty(),
                CeilingOutput {
                    rises: Some(&mut values),
                    ..Default::default()
                },
            );
        }
        roof_profiles(plan, index, graph, &mut values);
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
    // SAFETY: the caller's inputs stay readable for the whole call.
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

/// The floor of one room on the level that is being drawn.
struct RoomFloor<'r, 'a> {
    graph: FaceView<'r>,
    index: i32,
    tag: PlanRef<'a>,
    holes: PlanRef<'r>,
    top: f64,
    /// Whether the level stands on another one.
    upper: bool,
    /// Whether the foundation is a single slab under this level.
    slab: bool,
    garage: bool,
}

impl<'a> RoomFloor<'_, 'a> {
    fn draw(&self, s: &mut SceneSink<'a>) {
        let level = s.level();
        let base = level.num(c"elevation");
        let rgb = s.finish(
            self.tag,
            c"floor",
            if self.garage { 12368562 } else { 14137487 },
        );
        self.draw_layers(s, level, base, rgb);
        let bottom = if self.upper {
            base - level.num(c"floorThickness")
        } else {
            base
        };
        self.draw_skirt(s, bottom, rgb);
    }

    fn draw_sheet(&self, s: &mut SceneSink<'a>, top: f64, depth: f64, rgb: u32) {
        ceiling_sheet(
            s,
            self.graph.corners(self.index),
            top,
            depth,
            rgb,
            self.holes,
        );
    }

    /// Draw the finish, and the joists under the floor of an upper level.
    fn draw_layers(&self, s: &mut SceneSink<'a>, level: PlanRef<'a>, base: f64, rgb: u32) {
        let top = self.top;
        let below = fmin(top, base);
        if self.garage || self.slab {
            let depth = if !self.garage && top >= base - 0.001 {
                0.0625
            } else {
                let foundation = s.plan().field(c"foundation");
                foundation.number(c"slabThickness", 4.)
            };
            self.draw_sheet(s, top, (top - below) + depth, rgb);
            return;
        }
        if !self.upper {
            self.draw_sheet(s, top, (top - below) + 4., rgb);
            return;
        }
        let structure = self.tag.field(c"structure");
        let thickness = fmax(0.125, structure.number(c"floorFinish", 0.75));
        let bottom = below - level.number(c"floorThickness", 12.);
        let joists = below - if top > base { 0.75 } else { thickness };
        if joists > bottom + 0.01 {
            let lumber = s.surface(self.tag, c"structure", c"floor-structure", 14270618);
            self.draw_sheet(s, joists, joists - bottom, lumber);
        }
        self.draw_sheet(s, top, top - joists, rgb);
    }

    /// Cover the walls around a sunken floor, from the floor up to `bottom`.
    fn draw_skirt(&self, s: &mut SceneSink<'a>, bottom: f64, rgb: u32) {
        if self.top >= bottom - 0.01 {
            return;
        }
        let plan = s.plan();
        let ring = self.graph.corners(self.index);
        let sides = self.graph.boundary_edges(self.index);
        for (j, (&a, &side)) in ring.iter().zip(sides).enumerate() {
            let Some(edge) = side_stretch(self.graph.edges(), side) else {
                continue;
            };
            let wall = plan.field(c"walls").resolve_child(edge.wall);
            let b = ring[(j + 1) % ring.len()];
            if dist(a, b) < 0.01 || !shown(plan, c"walls", wall, c"walls") {
                continue;
            }
            let open = matches!(
                wall.text(c"kind").to_bytes(),
                b"divider" | b"railing" | b"deck-railing"
            );
            let paint = if open {
                rgb
            } else {
                let left = edge.left == self.index;
                s.wall_finish(wall, self.graph, left, self.index, 16052454)
            };
            s.quad(
                xyz(a, self.top),
                xyz(b, self.top),
                xyz(b, bottom),
                xyz(a, bottom),
                paint,
            );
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

/// An upright plane: local x runs along it, local y goes into the building
/// and local z is the height.
#[derive(Copy, Clone)]
struct Vertical {
    origin: V,
    along: V,
    inward: V,
}

impl Vertical {
    fn place(&self, q: V3) -> V3 {
        let offset = add(mul(self.along, q.x), mul(self.inward, q.y));
        xyz(add(self.origin, offset), q.z)
    }
}

/// Draws a sheet that stands upright, with one optional opening in it.
fn vertical_panel(
    s: &mut SceneSink<'_>,
    frame: &Vertical,
    ring: &[V],
    opening: Option<&[V]>,
    depth: f64,
    rgb: u32,
) {
    s.next_section();
    let mut profile = SheetProfile::new(ring);
    if let Some(opening) = opening {
        profile.cut(opening);
    }
    let mut emit = |points: [V3; 3], color: u32| {
        let [a, b, c] = points.map(|p| frame.place(p));
        s.triangle(a, b, c, color);
    };
    let area = profile.fill_triangles(depth, |_| depth, rgb, rgb, &mut emit);
    if area < 0. && (3..=8192).contains(&ring.len()) {
        slab_faces(ring, depth, |_| depth, rgb, rgb, emit);
    }
}

/// Draws a box in an upright plane. Each range runs from low to high.
fn local_box(
    s: &mut SceneSink<'_>,
    f: &Vertical,
    [x, x1]: [f64; 2],
    [low, high]: [f64; 2],
    [z, z1]: [f64; 2],
    rgb: u32,
) {
    let c = add(f.origin, mul(f.inward, (z + z1) * 0.5));
    let (a, b) = (add(c, mul(f.along, x)), add(c, mul(f.along, x1)));
    s.beam(a, b, z1 - z, low, high, rgb);
}

/// Draws the window in the front of a dormer. `ww` is half of its width.
fn dormer_window<'a>(
    s: &mut SceneSink<'a>,
    dormer: PlanRef<'a>,
    front: &Vertical,
    ww: f64,
    [sill, wh]: [f64; 2],
) {
    let top = sill + wh;
    let frame = s.finish(dormer, c"frame", 16052972);
    let trim = s.finish(dormer, c"trim", 16645111);
    let inner = [(-ww) + 2., ww - 2.];
    let middle = [(sill + wh * 0.5) - 0.75, sill + wh * 0.5 + 0.75];
    let (body, face) = ([0.5, 3.], [-0.75, 0.]);
    for (across, heights, depth, rgb) in [
        ([-ww, inner[0]], [sill, top], body, frame),
        ([inner[1], ww], [sill, top], body, frame),
        (inner, [sill, sill + 2.], body, frame),
        (inner, [top - 2., top], body, frame),
        (inner, middle, [0.3, 2.5], frame),
        ([(-ww) - 3., -ww], [sill - 1., top + 3.], face, trim),
        ([ww, ww + 3.], [sill - 1., top + 3.], face, trim),
        ([-ww, ww], [top, top + 3.], face, trim),
        ([(-ww) - 4., ww + 4.], [sill - 1.5, sill], [-1.75, 1.], trim),
    ] {
        local_box(s, front, across, heights, depth, rgb);
    }
    let pane = s.finish(dormer, c"glass", 11388626);
    let heights = [sill + 2., top - 2.];
    s.with_glazing(|s| local_box(s, front, inner, heights, [1.6, 1.85], pane));
}

/// Draws the walls and the window of a dormer in front of roof plane `roof`.
/// The sizes in `data` come from [`build_dormer`].
fn dormer_body<'a>(
    s: &mut SceneSink<'a>,
    roof: PlanRef<'_>,
    dormer: PlanRef<'a>,
    data: PlanRef<'_>,
) {
    let outline = data.field(c"front");
    if !(3..=32).contains(&outline.count()) {
        return;
    }
    let c = dormer.point(c"at");
    let u = unit(roof.point(c"up"));
    let a = perp(u);
    let h = data.num(c"base");
    let span = data.num(c"cheek");
    let edge = roof_elevation(roof, add(c, mul(u, span)));
    let half = fmax(12., dormer.number(c"width", 66.)) * 0.5;
    let ww = data.num(c"windowWidth") * 0.5;
    let wh = data.num(c"windowHeight");
    let side = [
        v(0., h - 1.5),
        v(span, edge - 1.5),
        v(span, edge),
        v(0., data.num(c"plate")),
    ];
    let siding = s.exterior_material();
    let paint = s.surface(dormer, c"walls", siding, 15657180);
    let sill = data.num(c"sill");
    let top = sill + wh;
    let opening = [v(-ww, sill), v(ww, sill), v(ww, top), v(-ww, top)];
    let front = Vertical {
        origin: c,
        along: a,
        inward: u,
    };
    let hole = (ww > 0.).then_some(&opening[..]);
    vertical_panel(s, &front, &ring_vec(outline), hole, 4.5, paint);
    for sign in [-1., 1.] {
        let cheek = Vertical {
            origin: add(c, mul(a, sign * half)),
            along: u,
            inward: mul(a, -sign),
        };
        vertical_panel(s, &cheek, &side, None, 4.5, paint);
    }
    if ww > 0. {
        dormer_window(s, dormer, &front, ww, [sill, wh]);
    }
}

/// A point at distance `z` above a roof plane, square to its slope.
fn skylight_point(roof: PlanRef<'_>, p: V, z: f64) -> V3 {
    let slope = roof.num(c"pitch") / 12.;
    let d = z / hypot(1., slope);
    xyz(
        sub(p, mul(roof.point(c"up"), slope * d)),
        roof_elevation(roof, p) + d,
    )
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

/// Draws a raised rim around outline `q`, between two heights above a roof.
fn skylight_rim(
    s: &mut SceneSink<'_>,
    roof: PlanRef<'_>,
    q: &[V],
    thickness: f64,
    [lo, hi]: [f64; 2],
    rgb: u32,
) {
    let mut out = vec![V::default(); q.len()];
    if !offset_outline(q, -thickness, &mut out) {
        return;
    }
    for i in 0..q.len() {
        let j = (i + 1) % q.len();
        let corners = [q[i], q[j], out[j], out[i]];
        let a = corners.map(|p| skylight_point(roof, p, lo));
        let b = corners.map(|p| skylight_point(roof, p, hi));
        for [p0, p1, p2, p3] in rim_faces(a, b) {
            s.quad(p0, p1, p2, p3, rgb);
        }
    }
}

/// Draws the curb, the frame and the glass of a skylight.
fn skylight_frame<'a>(s: &mut SceneSink<'a>, sky: PlanRef<'a>, roof: PlanRef<'_>, q: &[V]) {
    let z = clamp(sky.number(c"curb", 5.), 0.25, 96.);
    let frame = s.finish(sky, c"frame", 4801080);
    let mut inset = vec![V::default(); q.len()];
    if !offset_outline(q, 1.25, &mut inset) {
        inset.copy_from_slice(q);
    }
    skylight_rim(s, roof, q, 1.5, [-0.5, z], frame);
    skylight_rim(s, roof, &inset, 3.25, [z, z + 1.5], frame);
    let pane = s.finish(sky, c"glass", 8888236);
    let place = |p: V| skylight_point(roof, p, z + 0.9);
    let center = place(sky.point(c"center"));
    s.with_glazing(|s| {
        for (j, &p) in inset.iter().enumerate() {
            let next = inset[(j + 1) % inset.len()];
            s.triangle(center, place(p), place(next), pane);
        }
    });
}

/// Draws the sides of a shaft from a skylight down to the ceiling.
fn skylight_shaft<'a>(
    s: &mut SceneSink<'a>,
    sky: PlanRef<'a>,
    roof: PlanRef<'_>,
    q: &[V],
    ceiling: f64,
) {
    let name = s.plan().settings().text(c"roofCeilingMaterial");
    let paint = s.named_finish(sky, c"shaft", name, 16776437);
    let underside = |p: V| roof_elevation(roof, p) - roof.num(c"thickness");
    for (j, &a) in q.iter().enumerate() {
        let b = q[(j + 1) % q.len()];
        let (za, zb) = (underside(a), underside(b));
        if fmax(za, zb) <= ceiling {
            continue;
        }
        s.quad(
            xyz(a, ceiling),
            xyz(b, ceiling),
            xyz(b, fmax(zb, ceiling)),
            xyz(a, fmax(za, ceiling)),
            paint,
        );
    }
}

fn draw_dormers(s: &mut SceneSink<'_>, level: PlanRef<'_>) {
    let plan = s.plan();
    for dormer in plan.field(c"dormers").children() {
        if !dormer.is(c"levelId", level.id()) || !shown(plan, c"dormers", dormer, c"roof") {
            continue;
        }
        let host = Some(dormer.text(c"planeId"));
        let roof = roof_above(plan, level.id(), dormer.point(c"at"), host);
        let model = build_dormer(plan, dormer, roof);
        s.part(dormer, c"roof");
        if let Some(model) = model {
            dormer_body(s, roof, dormer, model.view());
        }
    }
}

/// Draws the dormers and skylights of one level. Every shaft also opens the
/// ceiling under it.
fn roof_windows(
    s: &mut SceneSink<'_>,
    level: PlanRef<'_>,
    rooms: FaceView<'_>,
    ceiling_holes: &mut Option<json::Owned>,
) {
    if s.framing() {
        return;
    }
    let plan = s.plan();
    let draw_roof = !s.omits_roofs();
    if draw_roof {
        draw_dormers(s, level);
    }
    let shafts = s.draws_ceilings() && layer_visible(plan, c"ceilings", true);
    for sky in plan.field(c"skylights").children() {
        if !sky.is(c"levelId", level.id()) {
            continue;
        }
        let center = sky.point(c"center");
        let roof = roof_above(plan, level.id(), center, Some(sky.text(c"planeId")));
        if roof.is_null() {
            continue;
        }
        let outline = SkyOutline::read(sky, roof);
        let q = outline.points();
        s.part(sky, c"roof");
        if draw_roof && !sky.flag(c"hole") && shown(plan, c"skylights", sky, c"roof") {
            skylight_frame(s, sky, roof, q);
        }
        if !shafts || !sky.flag(c"shaft") {
            continue;
        }
        ceiling_holes
            .get_or_insert_with(json::Owned::empty_array)
            .edit()
            .append_owned(owned_ring(q.iter().copied()));
        let room = rooms.room_at(center);
        let height = ceiling_for_room(plan, rooms, room, level.num(c"height"));
        skylight_shaft(s, sky, roof, q, level.num(c"elevation") + height);
    }
}

/// Draws a downspout at one end of a gutter, back to the wall and down to
/// just above the ground.
fn gutter_pipe(s: &mut SceneSink<'_>, e: &RoofSegment<'_>, end: bool, grade: f64, paint: u32) {
    let pipe = e
        .run
        .map_or_else(|| legacy_pipe(e, end), |run| run.pipes[usize::from(end)]);
    let along = perp(pipe.out);
    let a = pipe.inlet;
    let b = pipe.foot;
    let z = (e.ha + e.hb) * 0.5 - 4.;
    let h = pipe.bend;
    if h <= grade + 9. {
        return;
    }
    let width = |p: V| (sub(p, along), add(p, along));
    let (left, right) = width(a);
    s.beam(left, right, 3., z - 4., z, paint);
    pitched_beam(s, [a, b], [z - 2., h], 3., 3., paint);
    let (left, right) = width(b);
    s.beam(left, right, 3., grade + 6., h, paint);
    let foot = [b, add(b, mul(pipe.out, 8.))];
    pitched_beam(s, foot, [grade + 9., grade + 5.], 3., 3., paint);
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

/// Draws a gutter along an eave, closed at each end that has a downspout.
fn gutter_model(s: &mut SceneSink<'_>, e: &RoofSegment<'_>, paint: u32) {
    let plan = s.plan();
    let cfg = plan.settings();
    let section = gutter_section(cfg.is(c"roofGutterStyle", c"half-round"));
    let axis = unit(sub(e.b, e.a));
    let (start, end) = e.run.map_or((0., 0.), |r| (r.start, r.end));
    let left = |q: V| {
        xyz(
            add(
                add(e.a, mul(axis, start)),
                mul(if start > 0. { e.out } else { e.ma }, q.x),
            ),
            e.ha + q.y,
        )
    };
    let right = |q: V| {
        xyz(
            add(
                sub(e.b, mul(axis, end)),
                mul(if end > 0. { e.out } else { e.mb }, q.x),
            ),
            e.hb + q.y,
        )
    };
    let caps = v(3.5, -2.5);
    for pair in section.windows(2) {
        let (x0, x1) = (left(pair[0]), left(pair[1]));
        let (y0, y1) = (right(pair[0]), right(pair[1]));
        s.quad(x0, y0, y1, x1, paint);
        if e.down_a || e.cap_a || e.run.is_some() {
            s.triangle(left(caps), x0, x1, paint);
        }
        if e.down_b || e.cap_b || e.run.is_some() {
            s.triangle(right(caps), y1, y0, paint);
        }
    }
    let ground = plan.field(c"foundation").number(c"grade", -12.);
    let grade = if e.run.is_some() {
        finished_grade(plan)
    } else {
        cfg.number(c"grade", ground)
    };
    for (drawn, end) in [(e.down_a, false), (e.down_b, true)] {
        if drawn {
            gutter_pipe(s, e, end, grade, paint);
        }
    }
}

/// One edge of a roof with its trim: the boards, the soffit and the gutter.
struct RoofTrim<'e, 'a> {
    e: &'e RoofSegment<'a>,
    settings: PlanRef<'a>,
    /// The roof plane, or the dormer that the plane belongs to.
    owner: PlanRef<'a>,
    fascia: u32,
    soffit: u32,
}

impl RoofTrim<'_, '_> {
    fn has(&self, feature: &std::ffi::CStr) -> bool {
        roof_feature(self.settings, self.e.plane, feature)
    }

    /// The plane's own option when it has one, or else the setting.
    fn choice(
        &self,
        key: &std::ffi::CStr,
        setting: &std::ffi::CStr,
        value: &std::ffi::CStr,
    ) -> bool {
        let options = self.e.plane.field(c"options");
        if options.has(key) {
            options.is(key, value)
        } else {
            self.settings.is(setting, value)
        }
    }

    /// Height of the fascia board, measured along its face.
    fn board(&self) -> f64 {
        clamp(self.settings.number(c"fasciaHeight", 7.25), 1., 120.)
    }

    /// Draw a strip over both planes that meet in a ridge or a hip.
    fn draw_cap(&self, s: &mut SceneSink<'_>, cover: u32) {
        let e = self.e;
        for (sign, face) in [(-1., e.plane), (1., e.other)] {
            let out = mul(e.out, sign * 5.5);
            let (a, b) = (add(e.a, out), add(e.b, out));
            s.quad(
                xyz(e.a, e.ha + 1.),
                xyz(e.b, e.hb + 1.),
                xyz(b, roof_elevation(face, b) + 0.25),
                xyz(a, roof_elevation(face, a) + 0.25),
                cover,
            );
        }
    }

    /// Draw the board along the edge. A square cut follows the slope.
    fn draw_fascia(&self, s: &mut SceneSink<'_>) {
        let e = self.e;
        let h = self.board();
        let pitch = e.plane.num(c"pitch");
        let square = self.choice(c"cut", c"roofCut", c"square");
        let swing = if square && e.kind == RoofBoundary::Eave {
            (h * pitch) / 12.
        } else {
            0.
        };
        let dh = if swing > 0. {
            h / hypot(1., pitch / 12.)
        } else {
            h
        };
        if swing == 0. {
            let half = mul(e.out, 0.5);
            let ends = [add(e.a, half), add(e.b, half)];
            pitched_beam(s, ends, [e.ha, e.hb], 1., dh, self.fascia);
            return;
        }
        let shift = mul(e.out, ((-dh) * pitch) / 12.);
        let upper = [
            xyz(e.a, e.ha),
            xyz(e.b, e.hb),
            xyz(add(e.b, e.out), e.hb),
            xyz(add(e.a, e.out), e.ha),
        ];
        let lower = [
            (e.a, e.ha),
            (e.b, e.hb),
            (add(e.b, e.out), e.hb),
            (add(e.a, e.out), e.ha),
        ]
        .map(|(p, z)| xyz(add(p, shift), z - dh));
        for k in 0..4 {
            let j = (k + 1) % 4;
            s.quad(upper[k], upper[j], lower[j], lower[k], self.fascia);
        }
        s.quad(lower[3], lower[2], lower[1], lower[0], self.fascia);
    }

    fn draw_shadow_board(&self, s: &mut SceneSink<'_>) {
        let e = self.e;
        let half = mul(e.out, 0.5);
        let ends = [e.a, e.b].map(|p| add(add(p, half), e.out));
        let depth = self.settings.number(c"roofShadowBoardHeight", 3.5);
        let tops = [e.ha + 0.5, e.hb + 0.5];
        pitched_beam(s, ends, tops, 1., depth, self.fascia);
    }

    /// Fill the gap between the top of this plane and any plane above it.
    fn draw_upper_wall(&self, s: &mut SceneSink<'_>, level: PlanRef<'_>) {
        let e = self.e;
        let axis = perp(e.out);
        let len = dist(e.a, e.b);
        for other in s.plan().field(c"roofPlanes").children() {
            if e.plane.same_node(other)
                || !other.is(c"levelId", level.id())
                || other.has(c"dormerId")
            {
                continue;
            }
            let under = |p: V| roof_elevation(other, p) - other.num(c"thickness");
            for span in ring_intervals(other.field(c"outline"), e.a, axis, 0., len, 64) {
                let x = add(e.a, mul(axis, span.lo));
                let y = add(e.a, mul(axis, span.hi));
                let (h0, h1) = (under(x), under(y));
                if fmax(h0, h1) > e.ha + 0.5 {
                    s.quad(
                        xyz(x, e.ha),
                        xyz(y, e.ha),
                        xyz(y, fmax(h1, e.ha)),
                        xyz(x, fmax(h0, e.ha)),
                        15657180,
                    );
                }
            }
        }
    }

    /// The ends of the soffit. A flush eave stops at the faces of its wall.
    fn soffit_ends(&self) -> [V; 2] {
        let e = self.e;
        if !self.has(c"flushEave") || e.wall.is_null() {
            return [e.a, e.b];
        }
        let axis = perp(e.out);
        let x = dot(sub(e.wall.point(c"a"), e.a), axis);
        let y = dot(sub(e.wall.point(c"b"), e.a), axis);
        let half = e.wall.num(c"thickness") * 0.5;
        let before = fmax(0., fmin(x, y) - half);
        let after = fmax(0., dist(e.a, e.b) - fmax(x, y) - half);
        [add(e.a, mul(axis, before)), sub(e.b, mul(axis, after))]
    }

    /// Draw what is under the overhang: the soffit, a frieze board against
    /// the wall, and any rafter tails in the open.
    fn draw_overhang(&self, s: &mut SceneSink<'_>) {
        let e = self.e;
        let thickness = e.plane.num(c"thickness");
        let tails = self.has(c"rafterTails");
        let boxed = !self.choice(c"soffit", c"soffit", c"sloped");
        let [start, end] = self.soffit_ends();
        let back = mul(e.out, e.overhang);
        let (x, y) = (sub(start, back), sub(end, back));
        let edge = e.ha - fmax(thickness, self.board());
        let slope = roof_elevation(e.plane, x) - thickness;
        let wall = if boxed { edge } else { slope };
        if !tails || boxed {
            let rgb = self.soffit;
            s.quad(
                xyz(start, edge),
                xyz(end, edge),
                xyz(y, wall),
                xyz(x, wall),
                rgb,
            );
            if boxed {
                s.triangle(xyz(start, edge), xyz(x, wall), xyz(x, slope), rgb);
                s.triangle(xyz(end, edge), xyz(y, slope), xyz(y, wall), rgb);
            }
        }
        if self.has(c"frieze") && !e.wall.field(c"roof").flag(c"noFrieze") {
            let side = mul(e.out, 0.5);
            let depth = self.settings.number(c"roofFriezeHeight", 7.25);
            let ends = [add(x, side), add(y, side)];
            pitched_beam(s, ends, [wall, wall], 1., depth, self.fascia);
        }
        if tails {
            self.draw_rafter_tails(s);
        }
    }

    fn draw_rafter_tails(&self, s: &mut SceneSink<'_>) {
        let e = self.e;
        let axis = perp(e.out);
        let extra = self.settings.number(c"roofRafterTailLength", 8.);
        let spacing = clamp(self.settings.number(c"rafterSpacing", 24.), 4., 120.);
        let depth = e.plane.number(c"rafterDepth", 7.25);
        let mut t = spacing * 0.5;
        while t < e.span && t < spacing * 2048. {
            let from = add(e.a, mul(axis, t));
            let ends = [
                add(from, mul(e.out, extra)),
                sub(from, mul(e.out, e.overhang)),
            ];
            let tops = ends.map(|p| roof_elevation(e.plane, p) - 1.);
            pitched_beam(s, ends, tops, 1.5, depth, 12424810);
            t += spacing;
        }
    }

    /// Draw everything along an outside edge of the roof.
    fn draw_edge(&self, s: &mut SceneSink<'_>, level: PlanRef<'_>) {
        let e = self.e;
        let dormer = e.plane.has(c"dormerId");
        self.draw_fascia(s);
        if e.kind != RoofBoundary::Top && self.has(c"shadowBoards") {
            self.draw_shadow_board(s);
        }
        if e.kind == RoofBoundary::Top && !dormer {
            self.draw_upper_wall(s, level);
        }
    }
}

/// Draws the trim along every edge of the roofs on one level.
fn roof_trim(s: &mut SceneSink<'_>, level: PlanRef<'_>) {
    if s.omits_roofs() || s.framing() {
        return;
    }
    let plan = s.plan();
    let settings = plan.settings();
    for e in &roof_segments(plan, level) {
        let dormer = e.plane.has(c"dormerId");
        let owner = roof_owner(plan, e.plane);
        let group = if dormer { c"dormers" } else { c"roofPlanes" };
        if !shown(plan, group, owner, c"roof") {
            continue;
        }
        let name = |key| settings.text(key);
        let fascia = s.named_finish(owner, c"fascia", name(c"roofFasciaMaterial"), 16118764);
        let soffit = s.named_finish(owner, c"soffit", name(c"roofSoffitMaterial"), 15856105);
        let cover = s.named_finish(e.plane, c"surface", e.plane.text(c"material"), 6510161);
        let trim = RoofTrim {
            e,
            settings,
            owner,
            fascia,
            soffit,
        };
        if matches!(e.kind, RoofBoundary::Ridge | RoofBoundary::Hip) {
            if trim.has(c"ridgeCaps") {
                trim.draw_cap(s, cover);
            }
            continue;
        }
        if !e.kind.perimeter() {
            continue;
        }
        trim.draw_edge(s, level);
        if e.kind != RoofBoundary::Eave {
            continue;
        }
        if e.gutter {
            let material = name(c"roofGutterMaterial");
            let paint = s.named_finish(trim.owner, c"gutter", material, 16185078);
            gutter_model(s, e, paint);
        }
        if e.overhang >= 0.05 && !dormer {
            trim.draw_overhang(s);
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

/// What stays the same for every room and wall of the level being drawn.
struct LevelPass<'r, 'a> {
    /// The place of this level in the drawing.
    index: i32,
    level: PlanRef<'a>,
    base: f64,
    graph: FaceView<'r>,
    /// Openings in the floor and in the ceiling.
    below: PlanRef<'r>,
    above: PlanRef<'r>,
    ceilings: CeilingLevel<'r, 'a>,
}

impl<'a> LevelPass<'_, 'a> {
    /// Whether the main foundation carries this level.
    fn on_foundation(&self, plan: PlanRef<'_>) -> bool {
        plan.field(c"foundation").flag(c"built") && self.level.same_node(first_site_floor(plan))
    }

    /// Draw the floor of one room, or the deck or porch that replaces it.
    fn draw_floor(&self, s: &mut SceneSink<'a>, index: i32, tag: PlanRef<'a>) {
        let plan = s.plan();
        let foundation = plan.field(c"foundation");
        let main = self.on_foundation(plan);
        let kind = self.ceilings.profiles.kind(tag);
        let library = s.active_lookup().library;
        if room_platform_kind(library, plan, tag).is_some() {
            s.part(tag, c"decks");
            if shown(plan, c"roomTags", tag, c"decks") {
                let deck = deck_shape(library, plan, tag, Some(self.graph), index, false);
                deck_model(s, &deck);
            }
            return;
        }
        if !layer_visible(plan, c"floors", true) || kind == c"open-below" {
            return;
        }
        s.part(tag, c"floors");
        if s.framing() {
            return;
        }
        let garage = main && kind == c"garage";
        let mut top = self.base + floor_adjustment(tag);
        if garage {
            top -= foundation.number(c"garageDrop", 4.);
        }
        RoomFloor {
            graph: self.graph,
            index,
            tag,
            holes: self.below,
            top,
            upper: self.index > 0,
            slab: main && foundation.is(c"type", c"slab"),
            garage,
        }
        .draw(s);
    }

    /// Draw the floor and the ceiling of every room, and collect the walls
    /// that a sloping ceiling raises.
    fn draw_rooms(&self, s: &mut SceneSink<'a>, rises: &mut Vec<Rise>) {
        let plan = s.plan();
        let emit = s.draws_ceilings() && !s.framing() && layer_visible(plan, c"ceilings", true);
        for (room, i) in self.graph.rooms().iter().zip(0..) {
            s.set_room(i);
            let tag = room_tag(plan, room);
            self.draw_floor(s, i, tag);
            s.part(tag, c"ceilings");
            let emit = emit
                || !s.omits_roofs()
                    && self.ceilings.profiles.kind(tag) == c"porch"
                    && tag.field(c"ceiling").is(c"type", c"vaulted")
                    && layer_visible(plan, c"ceilings", true);
            if s.framing() || !(emit || sloping_ceiling(tag.field(c"ceiling"))) {
                continue;
            }
            self.ceilings.model(
                i,
                self.above,
                CeilingOutput {
                    sink: Some(&mut *s),
                    emit,
                    rises: Some(&mut *rises),
                    measure: None,
                },
            );
        }
        s.set_room(-1);
    }

    /// Draw every wall of this level that the camera should see.
    fn draw_walls(
        &self,
        s: &mut SceneSink<'a>,
        joints: &mut WallSearch<'a>,
        rises: &[Rise],
        hidden: &Hidden,
    ) {
        let plan = s.plan();
        for wall in plan.field(c"walls").children() {
            if wall.is(c"kind", c"deck-railing") {
                s.part(wall, c"decks");
                if wall.is(c"levelId", self.level.id()) && shown(plan, c"walls", wall, c"decks") {
                    let library = s.active_lookup().library;
                    let rails = deck_rails(library, plan, wall, Some(self.graph));
                    deck_model(s, &rails);
                }
                continue;
            }
            let footing = wall.is(c"kind", c"slab-footing");
            let layer = if footing { c"foundation" } else { c"walls" };
            if (s.framing() && !footing && !wall.is(c"kind", c"foundation"))
                || !wall.is(c"levelId", self.level.id())
                || !shown(plan, c"walls", wall, layer)
                || hidden.contains(wall.as_ptr().cast_mut())
            {
                continue;
            }
            s.set_section(true);
            s.part(wall, layer);
            s.next_solid();
            if s.opening_hosts().has(wall.id()) {
                s.set_section(false);
                self.draw_wall_openings(s, wall);
            } else {
                let identity = wall.as_ptr().cast_mut();
                let body = WallBody {
                    wall,
                    neighbors: joints.nearby(wall),
                    graph: self.graph,
                    profile: &rises[wall_run(rises, identity)],
                    base: self.base,
                };
                let thickness = if self.index != 0 {
                    self.level.num(c"floorThickness")
                } else {
                    0.
                };
                wall_model(s, &body, thickness, None);
            }
            s.set_section(false);
        }
    }

    /// Draw the windows and doors of a wall that is itself left out.
    fn draw_wall_openings(&self, s: &mut SceneSink<'a>, wall: PlanRef<'a>) {
        for opening in s.plan().field(c"openings").children() {
            if opening.is(c"wallId", wall.id()) {
                s.opening(opening, wall, self.base + opening.num(c"sill"));
            }
        }
    }

    /// Draw the furniture and fixtures of this level.
    fn draw_objects(&self, s: &mut SceneSink<'a>, hidden: &Hidden) {
        let plan = s.plan();
        let (catalog, library) = (s.lookup().library, s.active_lookup().library);
        for item in plan.field(c"objects").children() {
            let layer = match catalog_definition(catalog, item).text(c"layer") {
                name if name.is_empty() => c"objects",
                name => name,
            };
            if !item.is(c"levelId", self.level.id())
                || !shown(plan, c"objects", item, layer)
                || hidden.hides(item)
            {
                continue;
            }
            s.part(item, layer);
            let floor = self
                .graph
                .room(self.graph.room_at(item.xy()))
                .map_or(0., |room| {
                    room_base_offset(library, plan, self.level, room_tag(plan, room))
                });
            draw_object(s, item, self.base + floor + item.num(c"elevation"));
        }
    }

    /// Draw everything on this level but its openings in other levels.
    fn draw(&self, s: &mut SceneSink<'a>, joints: &mut WallSearch<'a>) {
        let plan = s.plan();
        let (catalog, library) = (s.lookup().library, s.active_lookup().library);
        if !s.framing() && self.index > 0 {
            s.layer(c"stairs");
            let mut rails = Rails::default();
            rails.guards(library, plan, self.index, Some(self.graph));
            render_rails(s, &rails);
        }
        s.set_section(true);
        s.owned_by(PlanRef::empty(), |out| {
            foundation_objects(out, self.level, self.graph, catalog, library);
        });
        s.set_section(false);
        if !s.framing() {
            s.layer(c"moldings");
            s.moldings();
            s.layer(c"corner-trim");
            s.corner_trim();
        }
        let mut rises = Vec::new();
        self.draw_rooms(s, &mut rises);
        if !s.framing() {
            roof_profiles(plan, self.index, self.graph, &mut rises);
        }
        rises.sort_by(rise_order);
        let hidden = s.facing_camera().map_or_else(Hidden::default, |eye| {
            Hidden::facing(plan.field(c"walls"), self.graph, eye)
        });
        self.draw_walls(s, joints, &rises, &hidden);
        if !s.framing() {
            self.draw_objects(s, &hidden);
            s.layer(c"cabinets");
            let lookup = s.active_lookup();
            s.owned_by(PlanRef::empty(), |out| {
                draw_kitchen(out, lookup, self.level);
            });
            s.layer(c"fireplaces");
            s.chimneys();
        }
        extras(s, self.level, self.graph);
    }
}

/// Finds what opens the floors and ceilings of one level, then draws it.
fn draw_level<'a>(
    s: &mut SceneSink<'a>,
    index: i32,
    graph: FaceView<'_>,
    stacks: &[Chimney],
    joints: &mut WallSearch<'a>,
) {
    let plan = s.plan();
    let levels = plan.field(c"levels");
    let level = levels.at(index);
    let next = levels.at(index + 1);
    let mut below = floor_stair_cuts(plan, index, None);
    let mut above = s
        .draws_ceilings()
        .then(|| floor_stair_cuts(plan, index + 1, None))
        .flatten();
    let (low, high) = chimneys::floor_cuts(plan, level, stacks);
    extend_rings(&mut below, low);
    extend_rings(&mut above, high);
    s.set_section(true);
    roof_windows(s, level, graph, &mut above);
    s.set_section(false);
    let sloped = graph
        .rooms()
        .iter()
        .any(|room| sloping_ceiling(room_tag(plan, room).field(c"ceiling")));
    let detect = (sloped || s.draws_ceilings()) && !next.is_null() && !graph.rooms().is_empty();
    let found = detect.then(|| DetectedFaces::new(plan, next.id()));
    let upper = found.as_ref().map(FaceView::detected);
    let ceilings = CeilingLevel::new(s.lookup(), index, graph, upper);
    if let Some(upper) = upper.filter(|_| s.draws_ceilings()) {
        open_to_above(&mut above, plan, ceilings.profiles, upper);
    }
    LevelPass {
        index,
        level,
        base: level.num(c"elevation"),
        graph,
        below: ring_list(&below),
        above: ring_list(&above),
        ceilings,
    }
    .draw(s, joints);
}

/// Draws the ground and everything that stands on it.
fn draw_site(s: &mut SceneSink<'_>) {
    let plan = s.plan();
    let ground = s.level();
    let top = s.top_level();
    let visible = top.is_null() || ground.num(c"elevation") <= top.num(c"elevation");
    let chosen = s.only_level().is_none_or(|id| id == ground.id());
    if !visible || s.framing() || !chosen {
        return;
    }
    if s.cut_floor().is_none()
        && !s.omits_roofs()
        && !s.skips_terrain()
        && layer_visible(plan, c"terrain", true)
    {
        s.layer(c"terrain");
        s.terrain();
    }
    s.landscape();
}

/// Draws each level that the scene asks for, from the lowest one up.
fn draw_levels(s: &mut SceneSink<'_>, stacks: &[Chimney]) {
    let plan = s.plan();
    let levels = plan.field(c"levels");
    let height = |level: PlanRef<'_>| level.num(c"elevation");
    let mut joints = WallSearch::new(plan.field(c"walls"));
    let top = s.top_level();
    let cut = s
        .cut_floor()
        .map_or(PlanRef::empty(), |id| levels.find_id(id));
    for (level, index) in levels.children().zip(0..) {
        if !top.is_null() && height(level) > height(top) {
            continue;
        }
        if !cut.is_null() {
            if height(level) > height(cut) {
                continue;
            }
            s.set_omit_roofs(level.same_node(cut));
        }
        if s.only_level().is_some_and(|id| id != level.id()) {
            continue;
        }
        s.set_level(level);
        s.with_rooms(level, |s, graph| {
            draw_level(s, index, graph, stacks, &mut joints);
        });
        s.set_section(true);
        s.layer(c"roof");
        roof_trim(s, level);
        s.set_section(false);
    }
}

/// Draws a whole house: its site, its levels, then its framing.
fn draw_scene(s: &mut SceneSink<'_>) {
    let plan = s.plan();
    s.set_room(-1);
    s.set_level(first_site_floor(plan));
    s.with_geometry(true, |s, stacks| {
        draw_site(s);
        draw_levels(s, stacks);
    });
    s.set_level(PlanRef::empty());
    if s.framing() || layer_visible(plan, c"framing", true) {
        s.framing_members();
    }
}

/// # Safety
/// The caller supplies a null pointer or an exclusive live scene, with its
/// plan, libraries and native callbacks. Nested draws use independent scene
/// records. Callbacks must not invalidate the drawing or retain the
/// temporary geometry passed to them. Terrain is only reached on the editor
/// thread or by a private render job.
#[no_mangle]
pub unsafe extern "C" fn scene_build(s: *mut Scene) {
    if let Some(scene) = std::ptr::NonNull::new(s) {
        // SAFETY: the caller's scene stays live and exclusive for this pass.
        draw_scene(&mut unsafe { SceneSink::bind(scene) });
    }
}

/// # Safety
/// The scene is null or has a live drawing and triangle sink. The outline
/// and holes are null or readable, and are copied before anything is drawn.
#[no_mangle]
pub unsafe extern "C" fn solid_loop(
    s: *mut Scene,
    pts: *mut Json,
    lo: f64,
    hi: f64,
    rgb: u32,
    holes: *mut Json,
) {
    // SAFETY: both lists are only read during this call.
    let (outline, holes) = unsafe { (PlanRef::from_raw(pts), PlanRef::from_raw(holes)) };
    if !(3..=8192).contains(&outline.count()) || hi <= lo {
        return;
    }
    if let Some(scene) = std::ptr::NonNull::new(s) {
        // SAFETY: the caller keeps the scene live for this solid.
        let mut sink = unsafe { SceneSink::bind(scene) };
        let ring = ring_vec(outline);
        let profile = SheetProfile::new(&ring).openings(holes.children());
        sink.flat_sheet(&profile, hi, hi - lo, rgb);
    }
}

/// # Safety
/// The scene is null or has a live drawing and triangle sink.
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
    if let Some(scene) = std::ptr::NonNull::new(s) {
        if width > 0.0001 && dist(a, b) > 0.0001 {
            // SAFETY: the caller keeps the scene live for this bar.
            unsafe { SceneSink::bind(scene) }.beam(a, b, width, lo, hi, rgb);
        }
    }
}

/// # Safety
/// The scene is null or has a live drawing and triangle sink, and `corners`
/// is null or points to four readable points.
#[no_mangle]
pub unsafe extern "C" fn model_block(
    s: *mut Scene,
    corners: *mut V,
    bottom: f64,
    top: f64,
    rgb: u32,
) {
    let Some(scene) = std::ptr::NonNull::new(s).filter(|_| !corners.is_null()) else {
        return;
    };
    // SAFETY: the corners are copied before any callback can run.
    let (mut sink, points) = unsafe { (SceneSink::bind(scene), corners.cast::<[V; 4]>().read()) };
    sink.block(points, bottom, top, rgb, rgb);
}

/// # Safety
/// The scene is null or has a live drawing and triangle sink.
#[no_mangle]
pub unsafe extern "C" fn model_quad(s: *mut Scene, a: V3, b: V3, c: V3, d: V3, rgb: u32) {
    if let Some(scene) = std::ptr::NonNull::new(s) {
        // SAFETY: the caller keeps the scene live for these two triangles.
        unsafe { SceneSink::bind(scene) }.quad(a, b, c, d, rgb);
    }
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
        // SAFETY: the caller keeps the scene live for this cylinder.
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
        // SAFETY: the header is only copied out, between scene passes.
        let count = || unsafe { (*ptr.as_ptr()).nstacks };
        // SAFETY: the scene and its record stay fixed until the sink drops.
        // Framing needs neither terrain nor catalog input.
        let mut sink = unsafe { SceneSink::bind(ptr) };
        let value = sink.with_geometry(true, |s, stacks| {
            assert!(stacks.is_empty());
            assert_eq!(count(), 0);
            let inner = s.with_geometry(true, |_, stacks| stacks.first().map(|_| count()));
            assert_eq!(count(), 0);
            inner
        });
        assert!(value.is_none());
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
            assert!(FaceView::from_raw(null_mut()).edges().is_empty());
            assert!(FaceView::from_raw(null_mut()).rooms().is_empty());
        }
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
        assert!(crt_copy_with_capacity::<f64>(&[], 64).is_null());
        let copy = crt_copy_with_capacity(&[1.0, 2.0, 3.0], 64);
        // SAFETY: the copy holds three values and is freed once, here.
        unsafe {
            assert_eq!(view(copy, 3), [1.0, 2.0, 3.0]);
            free(copy.cast());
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
        let faces = taper_faces([v(0.0, 0.0), v(8.0, 0.0)], [5.0, 9.0], 2.0, [1.0, -3.0]).map(xyzs);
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

/// Checks of what reaches the callbacks of a scene, and in which order.
#[cfg(test)]
mod drawing_tests {
    use super::*;
    use std::ffi::CStr;
    use std::ptr::NonNull;

    const SQUARE: [V; 4] = [
        V { x: 0.0, y: 0.0 },
        V { x: 10.0, y: 0.0 },
        V { x: 10.0, y: 10.0 },
        V { x: 0.0, y: 10.0 },
    ];

    #[derive(Clone, Debug, PartialEq)]
    struct Face {
        points: [(f64, f64, f64); 3],
        rgb: u32,
        glass: bool,
        /// The section counter that the callback sees.
        cut: i32,
    }

    /// Everything that a scene sends out, in order.
    #[derive(Default)]
    struct Tape {
        scene: *const Scene,
        faces: Vec<Face>,
        parts: Vec<(String, String)>,
    }

    impl Tape {
        fn add(&mut self, points: [V3; 3], rgb: u32, glass: bool) {
            // SAFETY: `record` keeps the scene in place while it draws, and
            // a sink holds no reference to it during a callback.
            let cut = unsafe { (*self.scene).cut_index };
            self.faces.push(Face {
                points: points.map(|p| (p.x, p.y, p.z)),
                rgb,
                glass,
                cut,
            });
        }

        /// The volume inside closed solids. Its sign tells which way their
        /// faces are wound, so one reversed face changes the result.
        fn volume(&self) -> f64 {
            self.faces
                .iter()
                .map(|face| {
                    let [a, b, c] = face.points;
                    let (x, y, z) = (
                        b.1 * c.2 - b.2 * c.1,
                        b.2 * c.0 - b.0 * c.2,
                        b.0 * c.1 - b.1 * c.0,
                    );
                    (a.0 * x + a.1 * y + a.2 * z) / 6.
                })
                .sum()
        }

        /// The sides of a tapered beam are wound the other way round from its
        /// top and bottom. Turn the sides, so that its volume adds up.
        fn turn_beam_sides(&mut self) {
            for beam in self.faces.chunks_mut(12) {
                for side in &mut beam[..8] {
                    side.points.swap(1, 2);
                }
            }
        }

        fn names(&self) -> Vec<&str> {
            self.parts.iter().map(|(layer, _)| layer.as_str()).collect()
        }
    }

    /// # Safety
    /// `user` is the tape of the scene that is being drawn.
    unsafe extern "C" fn solid(user: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
        // SAFETY: the tape is only reached from here while the scene draws.
        unsafe { &mut *user.cast::<Tape>() }.add([a, b, c], rgb, false);
    }

    /// # Safety
    /// `user` is the tape of the scene that is being drawn.
    unsafe extern "C" fn glass(user: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
        // SAFETY: the tape is only reached from here while the scene draws.
        unsafe { &mut *user.cast::<Tape>() }.add([a, b, c], rgb, true);
    }

    /// # Safety
    /// `user` is the tape of the scene, and the owner and layer are live.
    unsafe extern "C" fn part(
        user: *mut c_void,
        _level: *mut Json,
        owner: *mut Json,
        layer: *mut i8,
    ) {
        // SAFETY: the scene passes nodes of its drawing and terminated text.
        let (tape, owner, layer) = unsafe {
            (
                &mut *user.cast::<Tape>(),
                PlanRef::from_raw(owner),
                CStr::from_ptr(layer),
            )
        };
        let text = |name: &CStr| name.to_string_lossy().into_owned();
        tape.parts.push((text(layer), text(owner.id())));
    }

    /// Lend out a scene that records everything, and return its header too.
    fn record_native(mut scene: Scene, draw: impl FnOnce(NonNull<Scene>)) -> (Tape, Scene) {
        let mut tape = Tape::default();
        if scene.triangle.is_null() {
            scene.triangle = Triangle::new(solid);
        }
        scene.glass = Triangle::new(glass);
        scene.part = Some(part);
        let mut scene = Box::new(scene);
        let ptr = NonNull::from(&mut *scene);
        tape.scene = ptr.as_ptr();
        // SAFETY: the scene and the tape stay in place until the pass ends,
        // and neither is touched in between except by the callbacks.
        unsafe {
            (*ptr.as_ptr()).user = (&raw mut tape).cast();
            draw(ptr);
            let header = *ptr.as_ptr();
            (tape, header)
        }
    }

    fn record(scene: Scene, draw: impl FnOnce(&mut SceneSink<'_>)) -> (Tape, Scene) {
        record_native(scene, |scene| {
            // SAFETY: the recorder lends a live scene with matching callbacks.
            // Its drawing, if any, outlives the recording in every test.
            draw(&mut unsafe { SceneSink::bind(scene) });
        })
    }

    fn plan_scene(plan: &json::Owned) -> Scene {
        Scene {
            plan: plan.view().as_ptr().cast_mut(),
            ..Default::default()
        }
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn quads_and_prisms_keep_their_order_and_winding() {
        let at = |x: f64, y: f64| xyz(v(x, y), 0.);
        let (tape, _) = record(Scene::default(), |s| {
            s.quad(at(0., 0.), at(1., 0.), at(1., 1.), at(0., 1.), 7)
        });
        assert_eq!(
            tape.faces.iter().map(|f| f.points).collect::<Vec<_>>(),
            [
                [(0., 0., 0.), (1., 0., 0.), (1., 0., 1.)],
                [(1., 0., 1.), (0., 0., 1.), (0., 0., 0.)]
            ]
        );
        let (tape, _) = record(Scene::default(), |s| s.block(SQUARE, 1., 3., 7, 9));
        assert_eq!(tape.faces.len(), 12);
        // The walls come first, then the top and the bottom. Only the wall
        // from corner 2 to corner 3 has the side color.
        let colors: Vec<_> = tape.faces.iter().map(|f| f.rgb).collect();
        assert_eq!(colors, [7, 7, 7, 7, 9, 9, 7, 7, 7, 7, 7, 7]);
        assert_eq!(
            tape.faces[0].points,
            [(0., 1., 0.), (10., 1., 0.), (10., 3., 0.)]
        );
        assert!(tape.faces[8].points.iter().all(|p| p.1 == 3.));
        assert!(tape.faces[10].points.iter().all(|p| p.1 == 1.));
        near(tape.volume().abs(), 200.);
        let (empty, _) = record(Scene::default(), |s| s.block(SQUARE, 3., 3., 7, 7));
        assert!(empty.faces.is_empty());
    }

    #[test]
    fn every_solid_faces_the_same_way_as_a_block() {
        let volume = |draw: fn(&mut SceneSink<'_>)| record(Scene::default(), draw).0.volume();
        let sign = volume(|s| s.block(SQUARE, 0., 2., 1, 1)).signum();
        near(volume(|s| s.flat_slab(&SQUARE, 2., 2., 1)), sign * 200.);
        let hollow = volume(|s| {
            let hole = SQUARE.map(|p| add(mul(p, 0.2), v(4., 4.)));
            let mut profile = SheetProfile::new(&SQUARE);
            profile.cut(&hole);
            s.flat_sheet(&profile, 2., 2., 1);
        });
        near(hollow, sign * 192.);
        let wedge = volume(|s| wall_wedge(s, SQUARE, 0., [2., 4.], [1, 1]));
        near(wedge, sign * 300.);
    }

    #[test]
    fn tapered_beams_keep_their_mixed_winding() {
        let (mut tape, _) = record(Scene::default(), |s| {
            pitched_beam(s, [v(0., 0.), v(8., 0.)], [5., 9.], 2., 3., 1)
        });
        let (block, _) = record(Scene::default(), |s| s.block(SQUARE, 0., 1., 1, 1));
        near(tape.volume(), block.volume().signum() * -16.);
        tape.turn_beam_sides();
        near(tape.volume(), block.volume().signum() * 48.);
    }

    #[test]
    fn section_counters_follow_solids() {
        let solid = Scene {
            section_solid: true,
            cut_index: 4,
            ..Default::default()
        };
        // The counter moves before the first face of a solid.
        let (tape, end) = record(solid, |s| {
            s.block(SQUARE, 0., 1., 1, 1);
            s.with_glazing(|s| s.block(SQUARE, 0., 1., 2, 2));
            s.with_section(false, |s| s.block(SQUARE, 0., 1., 3, 3));
        });
        assert_eq!(end.cut_index, 5);
        assert!(end.section_solid);
        assert!(tape.faces.iter().all(|f| f.cut == 5));
        assert!(tape.faces.iter().all(|f| f.glass == (f.rgb == 2)));
        // A sheet always counts. Without a cut it also counts as a slab.
        let (_, end) = record(Scene::default(), |s| {
            s.flat_sheet(&SheetProfile::new(&SQUARE), 1., 1., 1)
        });
        assert_eq!((end.cut_index, end.section_solid), (2, false));
        // The counter stops at its limit.
        let full = Scene {
            cut_index: i32::MAX,
            ..Default::default()
        };
        assert_eq!(record(full, |s| s.next_solid()).1.cut_index, i32::MAX);
    }

    #[test]
    fn borrowed_header_fields_come_back() {
        let plan = json::Owned::from_bytes(br#"{"levels":[{"id":"L"}]}"#).unwrap();
        let (tape, end) = record(plan_scene(&plan), |s| {
            s.with_glass_walls(true, |s| s.beam(v(0., 0.), v(4., 0.), 1., 0., 1., 5));
            s.with_glass_walls(false, |s| s.beam(v(0., 0.), v(4., 0.), 1., 0., 1., 6));
            // Nothing is listening for section faces.
            s.with_cut_only(|s| s.block(SQUARE, 0., 1., 1, 1));
            let level = s.plan().field(c"levels").at(0);
            s.with_rooms(level, |_, graph| assert!(graph.rooms().is_empty()));
        });
        assert_eq!(tape.faces.len(), 24);
        assert!(tape.faces.iter().all(|f| f.glass == (f.rgb == 5)));
        assert!(end.faces.is_null());
        assert!(end.cut_only.is_null());
    }

    #[test]
    fn rails_fill_and_stop_at_the_flight_below() {
        assert_eq!(baluster_count(0., false), 1);
        assert_eq!(baluster_count(55., false), 9);
        assert_eq!(baluster_count(45., true), 9);
        let porch = json::Owned::from_bytes(br#"{"kind":"porch"}"#).unwrap();
        let custom = json::Owned::from_bytes(br#"{"railingMaterial":"oak"}"#).unwrap();
        assert_eq!(rail_finish_name(PlanRef::empty(), c"glass"), c"metal-black");
        assert_eq!(rail_finish_name(porch.view(), c"glass"), c"trim-white");
        assert_eq!(rail_finish_name(custom.view(), c"glass"), c"oak");

        let ends = [v(0., 0.), v(40., 0.)];
        let infill = |style: &CStr| {
            record(Scene::default(), |s| {
                deck_infill(s, PlanRef::empty(), ends, [0., 36.], style)
            })
            .0
        };
        let pane = infill(c"glass");
        assert_eq!(pane.faces.len(), 12);
        assert!(pane.faces.iter().all(|f| f.glass));
        assert_eq!(infill(c"cable").faces.len(), 9 * 12);
        assert_eq!(infill(c"horizontal").faces.len(), 5 * 12);
        assert_eq!(infill(c"balusters").faces.len(), 6 * 12);

        let run = RailRun {
            b: v(10., 0.),
            lower_b: 10.,
            follows: true,
            ..Default::default()
        };
        let reach = |above: f64| {
            let (tape, _) = record(Scene::default(), |s| {
                rail_crossbar(s, &run, above, [2., 1.], 1)
            });
            let points = tape.faces.iter().flat_map(|f| f.points);
            points.map(|p| p.0).fold(f64::NEG_INFINITY, f64::max)
        };
        near(reach(20.), 10.);
        near(reach(5.), 4.);
        assert_eq!(reach(0.), f64::NEG_INFINITY);
        // The panel is split where the flight below rises above its foot.
        let (mut panel, _) = record(Scene::default(), |s| {
            rail_panel(s, &run, [0., 1.], [20., 4.], 1., 1)
        });
        panel.turn_beam_sides();
        assert_eq!(panel.faces.len(), 24);
        near(panel.volume().abs(), 142.);
    }

    #[test]
    fn detailed_ceilings_are_measured_around_their_band() {
        let room = [v(0., 0.), v(120., 0.), v(120., 96.), v(0., 96.)];
        let measured = |spec: &str| {
            let spec = json::Owned::from_bytes(spec.as_bytes()).unwrap();
            let mut measure = RoomMeasure {
                ceiling: 11520.,
                ..Default::default()
            };
            DetailedCeiling::new(&room, spec.view(), PlanRef::empty()).measure(&mut measure);
            measure
        };
        let tray = measured(r#"{"type":"tray","trayCrown":true}"#);
        near(tray.crown, 288.);
        near(tray.board, 288. * 12.);
        let sloped = measured(r#"{"type":"tray","traySides":"sloped","trayCrown":true}"#);
        assert_eq!(sloped.crown, 0.);
        near(sloped.board, (5040. - 2160.) * (sqrt(2.) - 1.));
        // The band is too wide for this room, so nothing is added.
        assert_eq!(measured(r#"{"type":"tray","trayInset":60}"#).board, 0.);
        let spec = json::Owned::from_bytes(br#"{"type":"coffered"}"#).unwrap();
        let (mut along, mut across) = (0, 0);
        DetailedCeiling::new(&room, spec.view(), PlanRef::empty()).beams(&room, |second, ring| {
            *(if second { &mut across } else { &mut along }) += 1;
            near(
                outline_area(ring).abs() / 6.,
                if second { 96. } else { 120. },
            );
        });
        assert_eq!((along, across), (1, 2));
    }

    #[test]
    fn height_planes_meet_at_a_ridge() {
        let plane = |x: f64, offset: f64| HeightPlane {
            slope: v(x, 0.),
            offset,
            zone: 0,
        };
        let gable = [plane(1., 0.), plane(-1., 10.)];
        let area = |active: &[HeightPlane], k| outline_area(&lowest_part(SQUARE, active, k)).abs();
        near(area(&gable, 0), 50.);
        near(area(&gable, 1), 50.);
        // The first of two equal planes wins, and a higher one never shows.
        let flat = [plane(0., 4.), plane(0., 4.), plane(0., 9.)];
        near(area(&flat, 0), 100.);
        assert!(lowest_part(SQUARE, &flat, 1).len() < 3);
        assert!(lowest_part(SQUARE, &flat, 2).len() < 3);

        let mut zones = CeilingCuts::new(PlanRef::empty());
        let mut measure = RoomMeasure::default();
        let mut env = Envelope {
            holes: 0,
            low: f64::INFINITY,
            rises: None,
            ring: &SQUARE,
            sides: &[],
            edges: &[],
            walls: PlanRef::empty(),
            level: 0.,
            measure: None,
            shed: None,
            cutouts: Vec::new(),
            planes: gable.to_vec(),
        };
        env.low = 2.;
        env.measure = Some(&mut measure);
        let profile = zones.profile(&SQUARE);
        let (tape, _) = record(Scene::default(), |s| {
            assert!(sweep_envelope(Some(s), &profile, &mut env, 0.5, 3) >= 0.);
        });
        // Two slopes of three units each, with a level strip at either side.
        near(measure.board, 40. + 60. * sqrt(2.));
        near(measure.peak, 5.);
        near(tape.volume().abs(), 50.);

        let mut env = Envelope {
            measure: None,
            rises: None,
            holes: 0,
            low: 0.,
            ring: &[],
            sides: &[],
            edges: &[],
            walls: PlanRef::empty(),
            level: 0.,
            shed: None,
            cutouts: Vec::new(),
            planes: Vec::new(),
        };
        for _ in 0..MAX_PLANES {
            add_zone(&mut env, &mut zones, Some(SQUARE.to_vec()), 1., v(0., 0.));
        }
        assert_eq!((env.planes.len(), zones.rings.len()), (94, 94));
        assert_eq!(env.planes[93].zone, 94);
    }

    #[test]
    fn upright_panels_open_for_windows() {
        let front = Vertical {
            origin: v(5., 7.),
            along: v(0., 1.),
            inward: v(-1., 0.),
        };
        let p = front.place(V3 {
            x: 2.,
            y: 3.,
            z: 11.,
        });
        assert_eq!((p.x, p.y, p.z), (2., 11., 9.));
        let window = SQUARE.map(|p| add(mul(p, 0.5), v(2., 2.)));
        let area = |opening: Option<&[V]>| {
            let (tape, _) = record(Scene::default(), |s| {
                vertical_panel(s, &front, &SQUARE, opening, 2., 1)
            });
            tape.volume().abs()
        };
        near(area(None), 200.);
        near(area(Some(&window)), 150.);
        let (tape, end) = record(Scene::default(), |s| {
            local_box(s, &front, [0., 4.], [1., 3.], [0., 0.5], 1)
        });
        near(tape.volume().abs(), 4.);
        assert_eq!(end.cut_index, 0);
    }

    #[test]
    fn roofs_read_heights_and_finishes_from_their_owner() {
        let plan = json::Owned::from_bytes(
            br#"{"dormers":[{"id":"d"}],"roofPlanes":[
              {"id":"r","baseHeight":100,"pitch":6,"baseA":{"x":0,"y":10},"up":{"x":0,"y":1}},
              {"id":"c","dormerId":"d"}]}"#,
        )
        .unwrap();
        let roofs = plan.view().field(c"roofPlanes");
        near(roof_elevation(roofs.at(0), v(50., 34.)), 112.);
        near(sheet_height(roofs.at(0), 5., v(50., 34.)), 112.);
        near(sheet_height(PlanRef::empty(), 5., v(50., 34.)), 5.);
        assert_eq!(roof_owner(plan.view(), roofs.at(0)).id(), c"r");
        assert_eq!(roof_owner(plan.view(), roofs.at(1)).id(), c"d");
    }

    const HOUSE: &[u8] = br#"{"version":2,
      "settings":{"gutters":true,"fasciaHeight":7.25},
      "levels":[{"id":"L1","elevation":0,"height":96,"floorThickness":12}],
      "walls":[
        {"id":"w1","levelId":"L1","a":{"x":0,"y":0},"b":{"x":240,"y":0},"thickness":6,"height":96},
        {"id":"w2","levelId":"L1","a":{"x":240,"y":0},"b":{"x":240,"y":180},"thickness":6,"height":96},
        {"id":"w3","levelId":"L1","a":{"x":240,"y":180},"b":{"x":0,"y":180},"thickness":6,"height":96},
        {"id":"w4","levelId":"L1","a":{"x":0,"y":180},"b":{"x":0,"y":0},"thickness":6,"height":96}],
      "openings":[{"id":"o1","wallId":"w1","kind":"window","offset":120,"width":36,"height":48,"sill":32}],
      "roomTags":[{"id":"t1","levelId":"L1","at":{"x":120,"y":90},"ceiling":{"type":"tray","height":96}}],
      "stairs":[{"id":"s1","levelId":"L1","type":"straight","x":60,"y":60,"width":36,"rise":96,"risers":13,"tread":10,"railLeft":true,"railStyle":"balusters","railHeight":36}],
      "decks":[{"id":"d1","levelId":"L1","kind":"deck","pts":[{"x":250,"y":0},{"x":370,"y":0},{"x":370,"y":96},{"x":250,"y":96}],"steps":{"edge":1,"width":48,"at":0.5}}],
      "roofPlanes":[{"id":"r1","levelId":"L1","baseA":{"x":0,"y":0},"baseB":{"x":240,"y":0},"up":{"x":0,"y":1},"baseHeight":96,"pitch":6,"thickness":8,
        "outline":[{"x":-12,"y":-12},{"x":252,"y":-12},{"x":252,"y":192},{"x":-12,"y":192}]}]}"#;

    fn house(change: impl Fn(&mut Scene)) -> (Tape, Scene) {
        let plan = json::Owned::from_bytes(HOUSE).unwrap();
        with_test_editor(|| {
            let mut scene = plan_scene(&plan);
            scene.ceilings = true;
            change(&mut scene);
            record(scene, draw_scene)
        })
    }

    #[test]
    fn a_house_is_drawn_in_order_and_leaves_the_scene_as_it_was() {
        let (tape, end) = house(|_| {});
        assert!(tape.faces.len() > 500);
        assert!(tape.faces.iter().all(|f| {
            f.points
                .iter()
                .all(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite())
        }));
        let place = |layer: &str, owner: &str| {
            tape.parts
                .iter()
                .position(|(l, o)| l == layer && o == owner)
                .unwrap_or_else(|| panic!("no {layer} {owner} in {:?}", tape.parts))
        };
        let order = [
            place("walls", "w1"),
            place("windows", "o1"),
            place("walls", "w2"),
            place("walls", "w4"),
        ];
        assert!(order.is_sorted());
        assert!(tape.names().contains(&"stairs"));
        assert!(tape.names().contains(&"roof"));
        assert!(tape.parts.iter().any(|(_, owner)| owner == "d1"));
        assert!(end.faces.is_null() && end.stacks.is_null() && end.ground.is_null());
        assert!(!end.section_solid);
        assert!(end.cut_index > 0);
        let (again, _) = house(|_| {});
        assert!(tape.faces == again.faces);
        assert_eq!(tape.parts, again.parts);
    }

    #[test]
    fn scene_options_leave_out_whole_layers() {
        let (bare, _) = house(|s| s.omit_roofs = true);
        assert!(!bare.parts.iter().any(|(_, owner)| owner == "r1"));
        let (other, _) = house(|s| s.only_level = c"L2".as_ptr().cast_mut());
        assert!(!other.names().contains(&"walls"));
    }

    #[test]
    fn rooms_and_walls_agree_on_heights_and_areas() {
        let plan = json::Owned::from_bytes(HOUSE).unwrap();
        with_test_editor(|| {
            let found = DetectedFaces::new(plan.view(), c"L1");
            let graph = FaceView::detected(&found);
            // SAFETY: the plan is live, and empty libraries are never read.
            let lookup =
                unsafe { SurfaceLookup::read(Library::default(), plan.view().as_ptr().cast_mut()) };
            let rooms = measured_rooms(lookup, 0, graph);
            assert_eq!(rooms.len(), 1);
            near(rooms[0].ceiling, 234. * 174.);
            near(rooms[0].peak, 108.);
            near(highest_ceiling(lookup, 0, graph, 0), 108.);
            near(highest_ceiling(lookup, 0, graph, 7), 0.);
            near(highest_ceiling(lookup, 9, graph, 0), 0.);
            let heights = room_heights(
                lookup,
                plan.view().field(c"levels").at(0),
                graph,
                v(120., 90.),
            );
            assert_eq!((heights.floor, heights.ceiling), (0., 96.));
            // The roof raises both walls that run up its slope.
            let rises = WallRises::collect(lookup, 0, graph);
            let walls = plan.view().field(c"walls");
            for (id, x) in [(c"w2", 60.), (c"w4", 120.)] {
                let wall = walls.find_id(id);
                let own = rises.for_wall(wall);
                assert!(!own.is_empty());
                near(wall_profile_height(wall, own, x, x), 96. + 30. - 8.);
            }
        });
    }

    #[test]
    fn exports_accept_null_and_empty_input() {
        let nothing = null_mut::<Json>();
        let origin = V::default();
        let corner = xyz(origin, 0.);
        // SAFETY: every pointer is null, or a local that outlives the call.
        unsafe {
            assert_eq!(color(null_mut(), 7), 7);
            assert!(!valid_color(null_mut()));
            assert_eq!(material(Library::default(), null_mut(), 7), 7);
            assert_eq!(
                material(Library::default(), c"oak".as_ptr().cast_mut(), 7),
                7
            );
            assert!(definition(Library::default(), nothing).is_null());
            assert!(item_variant(nothing, nothing).is_null());
            footprint(origin, 0., 1., 1., null_mut());
            model_symbol(
                nothing,
                nothing,
                nothing,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert_eq!(roof_z(nothing, origin), 0.);
            assert!(roof_openings(nothing).is_null());
            assert_eq!(roof_footprint_area(nothing), 0.);
            assert_eq!(sheet_area(nothing, nothing), 0.);
            assert_eq!(
                CStr::from_ptr(deck_rail_material(nothing, null_mut())),
                c"trim-white"
            );

            let none = null_mut::<Scene>();
            scene_build(none);
            object_model(none, nothing, 0.);
            catalog_mesh(none, nothing, nothing, 0.);
            solid_loop(none, nothing, 0., 1., 0, nothing);
            bar_model(none, origin, v(9., 0.), 1., 0., 1., 0);
            let mut q = SQUARE;
            model_block(none, q.as_mut_ptr(), 0., 1., 0);
            model_quad(none, corner, corner, corner, corner, 0);
            cylinder_model(none, corner, corner, 1., 1., 8, 0);

            let (mut lo, mut hi) = (3., 4.);
            span_axis(null_mut(), v(1., 0.), &mut lo, &mut hi);
            assert_eq!((lo, hi), (0., 0.));
            span_axis(null_mut(), v(1., 0.), null_mut(), null_mut());
            let axis = rise_axis(null_mut(), nothing, null_mut(), true);
            assert_eq!((axis.x, axis.y), (0., 1.));
            assert!(!overlaps_room(null_mut(), q.as_mut_ptr(), 4));
            let mut room = Room {
                p: null_mut(),
                label: origin,
                n: 0,
                area: 0.,
                tag: nothing,
                edges: null_mut(),
                standard_area: 0.,
                bounds: Bounds::default(),
            };
            assert!(!overlaps_room(&mut room, null_mut(), 4));
            assert!(!overlaps_room(&mut room, q.as_mut_ptr(), -4));

            let empty = Profiles::default();
            assert!(wall_profile(empty, nothing).items.is_null());
            assert_eq!(
                top_at(nothing, empty, 0., 0.),
                wall_profile_height(PlanRef::empty(), &[], 0., 0.)
            );
        }
        with_test_editor(|| {
            let library = Library::default();
            // SAFETY: null trees and graphs read as empty ones.
            unsafe {
                assert_eq!(room_offset(nothing, nothing, null_mut(), origin), 0.);
                let mut floor = 5.;
                let z = ceiling_at(library, nothing, nothing, null_mut(), origin, &mut floor);
                assert_eq!((z, floor), (96., 0.));
                assert_eq!(
                    ceiling_at(library, nothing, nothing, null_mut(), origin, null_mut()),
                    96.
                );
                assert_eq!(ceiling_peak(library, nothing, 0, null_mut(), 0), 0.);
                assert!(measure_rooms(library, nothing, 0, null_mut()).is_null());
                let all = build_wall_profiles(library, nothing, 0, null_mut());
                assert!(all.items.is_null() && all.n == 0 && all.capacity == 0);
                assert_eq!(
                    wall_region_area(library, nothing, nothing, null_mut(), Profiles::default()),
                    0.
                );
                let mut scene = Scene::default();
                scene_build(&mut scene);
                assert_eq!(scene.cut_index, 0);
            }
        });
    }

    #[test]
    fn exported_solids_match_the_safe_ones() {
        let (safe, _) = record(Scene::default(), |s| {
            s.block(SQUARE, 1., 2., 7, 7);
            s.beam(v(0., 0.), v(8., 6.), 2., 0., 3., 8);
            s.flat_sheet(&SheetProfile::new(&SQUARE), 4., 3., 9);
        });
        let ring = owned_ring(SQUARE);
        let (native, _) = record_native(Scene::default(), |scene| {
            let (scene, mut q) = (scene.as_ptr(), SQUARE);
            // SAFETY: the recorder lends a live scene, the corners are a
            // local copy, and the ring outlives this draw.
            unsafe {
                model_block(scene, q.as_mut_ptr(), 1., 2., 7);
                model_block(scene, null_mut(), 1., 2., 7);
                bar_model(scene, v(0., 0.), v(8., 6.), 2., 0., 3., 8);
                bar_model(scene, v(0., 0.), v(0., 0.), 2., 0., 3., 8);
                let outline = ring.view().as_ptr().cast_mut();
                solid_loop(scene, outline, 1., 4., 9, null_mut());
                solid_loop(scene, outline, 4., 4., 9, null_mut());
            }
        });
        assert_eq!(safe.faces, native.faces);
    }
}
