use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::io::{Read, Seek, SeekFrom, Write};
const STUDIO_BATCH: i32 = 21845;
#[repr(C)]
#[derive(Copy, Clone)]
struct StudioFace {
    pub rgb: u32,
    pub xyz: [f32; 9],
}
const STUDIO_COLOR_BYTES: usize = 2097152;

/// The 3D Studio writer state: the open batch, one bit per 24 bit colour
/// that already has a material, and a block buffer reused by every flush.
struct Studio {
    batch: Vec<StudioFace>,
    defined: Vec<u8>,
    out: Vec<u8>,
    objects: u32,
    colors: u32,
}

impl Studio {
    /// None when the memory is not available.
    fn new() -> Option<Self> {
        let mut batch: Vec<StudioFace> = Vec::new();
        batch.try_reserve_exact(STUDIO_BATCH as usize).ok()?;
        Some(Self {
            batch,
            defined: filled(0u8, STUDIO_COLOR_BYTES)?,
            out: Vec::new(),
            objects: 0,
            colors: 0,
        })
    }
}

/// A vector holding `n` copies of `value`, or None when memory runs out.
fn filled<T: Clone>(value: T, n: usize) -> Option<Vec<T>> {
    let mut items: Vec<T> = Vec::new();
    items.try_reserve_exact(n).ok()?;
    items.resize(n, value);
    Some(items)
}

/// Writes a byte slice to a C stream. Errors are left to `ferror`, as before.
unsafe fn write_bytes(f: *mut c_void, bytes: &[u8]) -> bool {
    bytes.is_empty() || fwrite(bytes.as_ptr() as *mut c_void, 1usize, bytes.len(), f) == bytes.len()
}

unsafe fn write16(f: *mut c_void, value: u16) {
    write_bytes(f, &value.to_ne_bytes());
}

unsafe fn write32(f: *mut c_void, value: u32) {
    write_bytes(f, &value.to_ne_bytes());
}

unsafe fn chunk(f: *mut c_void, id0: u16, size: u32) {
    write16(f, id0);
    write32(f, size);
}

fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_ne_bytes());
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_ne_bytes());
}

fn put_chunk(out: &mut Vec<u8>, id0: u16, size: u32) {
    put16(out, id0);
    put32(out, size);
}

/// Copies text into a fixed, zero filled field and always keeps the final
/// byte as the terminator, the way `snprintf` truncates.
fn fixed_name<const N: usize>(text: &str) -> [u8; N] {
    let mut name = [0u8; N];
    let room = N.saturating_sub(1);
    for (slot, byte) in name.iter_mut().take(room).zip(text.bytes()) {
        *slot = byte;
    }
    name
}

fn studio_name(rgb: u32) -> [u8; 8] {
    fixed_name(&format!("C{:06X}", rgb))
}

fn studio_color(out: &mut Vec<u8>, tag: u16, rgb: u32, scale: f64) {
    put_chunk(out, tag, 15u32);
    put_chunk(out, 17u16, 9u32);
    for shift in [16u32, 8, 0] {
        out.push(round((((rgb >> shift) & 255u32) as f64) * scale) as i32 as u8);
    }
}

fn studio_material(out: &mut Vec<u8>, rgb: u32) {
    put_chunk(out, 45055u16, 85u32);
    put_chunk(out, 40960u16, 14u32);
    out.extend_from_slice(&studio_name(rgb));
    studio_color(out, 40976u16, rgb, 0.2f64);
    studio_color(out, 40992u16, rgb, 1.0f64);
    studio_color(out, 41008u16, 3158064u32, 1.0f64);
    put_chunk(out, 41040u16, 14u32);
    put_chunk(out, 48u16, 8u32);
    put16(out, 0u16);
    put_chunk(out, 41089u16, 6u32);
}

/// Appends the materials first seen in a colour sorted batch, then one mesh
/// object holding the batch. Returns false when the colour table is full, a
/// colour does not fit the 24 bit bitmap, or the batch is too large. Bytes
/// already appended on failure match what the old writer had emitted.
fn studio_block(
    batch: &[StudioFace],
    defined: &mut [u8],
    colors: &mut u32,
    objects: &mut u32,
    out: &mut Vec<u8>,
) -> bool {
    if batch.len() > STUDIO_BATCH as usize {
        return false;
    }
    let n: u32 = batch.len() as u32;
    let mut groups: u32 = 0u32;
    for (i, face) in batch.iter().enumerate() {
        let rgb: u32 = face.rgb;
        if i != 0 && batch[i - 1].rgb == rgb {
            continue;
        }
        groups += 1;
        let Some(byte) = defined.get_mut((rgb >> 3) as usize) else {
            return false;
        };
        let bit: u8 = (1u32 << (rgb & 7u32)) as u8;
        if (*byte & bit) == 0 {
            *colors = colors.wrapping_add(1);
            if *colors > 65535u32 {
                return false;
            }
            *byte |= bit;
            studio_material(out, rgb);
        }
    }
    let verts: u32 = 8u32 + 36u32 * n;
    let faces: u32 = 8u32 + 8u32 * n + 16u32 * groups + 2u32 * n + 6u32 + 4u32 * n;
    let mesh: u32 = 6u32 + verts + 54u32 + faces;
    *objects = objects.wrapping_add(1);
    let name: [u8; 10] = fixed_name(&format!("M{:08}", *objects));
    out.reserve(16usize + mesh as usize);
    put_chunk(out, 16384u16, 16u32 + mesh);
    out.extend_from_slice(&name);
    put_chunk(out, 16640u16, mesh);
    put_chunk(out, 16656u16, verts);
    put16(out, (3u32 * n) as u16);
    for face in batch {
        for value in face.xyz {
            out.extend_from_slice(&value.to_ne_bytes());
        }
    }
    const IDENTITY: [f32; 12] = [
        1.0f32, 0.0f32, 0.0f32, 0.0f32, 1.0f32, 0.0f32, 0.0f32, 0.0f32, 1.0f32, 0.0f32, 0.0f32,
        0.0f32,
    ];
    put_chunk(out, 16736u16, 54u32);
    for value in IDENTITY {
        out.extend_from_slice(&value.to_ne_bytes());
    }
    put_chunk(out, 16672u16, faces);
    put16(out, n as u16);
    for i in 0..n {
        put16(out, (3u32 * i) as u16);
        put16(out, (3u32 * i + 1u32) as u16);
        put16(out, (3u32 * i + 2u32) as u16);
        put16(out, 7u16);
    }
    let mut start: usize = 0;
    for group in batch.chunk_by(|a, b| a.rgb == b.rgb) {
        let count: u32 = group.len() as u32;
        put_chunk(out, 16688u16, 16u32 + 2u32 * count);
        out.extend_from_slice(&studio_name(group[0].rgb));
        put16(out, count as u16);
        for j in start..start + group.len() {
            put16(out, j as u16);
        }
        start += group.len();
    }
    put_chunk(out, 16720u16, 6u32 + 4u32 * n);
    for _ in 0..n {
        put32(out, 1u32);
    }
    true
}

unsafe fn studio_flush(s: &mut Studio, f: *mut c_void) -> bool {
    if s.batch.is_empty() {
        return true;
    }
    // Preserve the Windows sort order for faces of the same colour.
    crt_sort(&mut s.batch, |a, b| a.rgb.cmp(&b.rgb));
    s.out.clear();
    let ok: bool = studio_block(
        &s.batch,
        &mut s.defined,
        &mut s.colors,
        &mut s.objects,
        &mut s.out,
    );
    write_bytes(f, &s.out);
    if !ok {
        return false;
    }
    s.batch.clear();
    return ferror(f) == 0 && _ftelli64(f) <= 512i64 * 1024i64 * 1024i64;
}

fn linear(byte: u32) -> f64 {
    let x: f64 = ((byte & 255u32) as f64) / 255.0f64;
    return if x <= 0.04045f64 {
        (x / 12.92f64)
    } else {
        pow((x + 0.055f64) / 1.055f64, 2.4f64)
    };
}

const MESH_BATCH: i32 = 16384;
const VERTEX_SLOTS: i32 = 131072;
const MAX_PARTS: i32 = 65536;
const MAX_FINISHES: i32 = 8192;
const MAX_MODEL_BYTES: i32 = 536870912;
const MAX_TRIANGLES: i32 = 4000000;
#[derive(Copy, Clone)]
struct ModelFormat {
    command: i32,
    name: &'static std::ffi::CStr,
    extension: &'static str,
    filter: &'static str,
}
const MODEL_FORMATS: &[ModelFormat; 8] = &[
    ModelFormat {
        command: GLB_FILE,
        name: c"glb",
        extension: "glb",
        filter: "Binary glTF (*.glb)\0*.glb\0",
    },
    ModelFormat {
        command: GLTF_FILE,
        name: c"gltf",
        extension: "gltf",
        filter: "glTF (*.gltf)\0*.gltf\0",
    },
    ModelFormat {
        command: DAE_FILE,
        name: c"dae",
        extension: "dae",
        filter: "COLLADA (*.dae)\0*.dae\0",
    },
    ModelFormat {
        command: OBJ_FILE,
        name: c"obj",
        extension: "obj",
        filter: "Wavefront OBJ (*.obj)\0*.obj\0",
    },
    ModelFormat {
        command: STUDIO_FILE,
        name: c"3ds",
        extension: "3ds",
        filter: "3D Studio (*.3ds)\0*.3ds\0",
    },
    ModelFormat {
        command: DXF3D_FILE,
        name: c"dxf",
        extension: "dxf",
        filter: "3D DXF (*.dxf)\0*.dxf\0",
    },
    ModelFormat {
        command: STL_FILE,
        name: c"stl",
        extension: "stl",
        filter: "Binary STL (*.stl)\0*.stl\0",
    },
    ModelFormat {
        command: USDZ_FILE,
        name: c"usdz",
        extension: "usdz",
        filter: "USDZ (*.usdz)\0*.usdz\0",
    },
];
fn model_format(options: PlanRef) -> Option<ModelFormat> {
    MODEL_FORMATS
        .iter()
        .copied()
        .find(|f| options.is(c"format", f.name))
}

pub(crate) fn model_defaults(command: i32) -> Option<json::Owned> {
    let command = if command == MODEL_EXPORT {
        GLB_FILE
    } else {
        command
    };
    let format = MODEL_FORMATS.iter().find(|f| f.command == command)?;
    let mut options = json::Owned::empty_object();
    let mut edit = options.edit();
    edit.set_text(c"format", format.name);
    edit.set_text(c"units", c"m");
    edit.set_text(c"scale", c"100");
    edit.set_text(c"dwgVersion", c"ACAD2018");
    edit.set_text(c"version", c"AC1018");
    edit.set_flag(c"aci", false);
    for key in [
        c"model",
        c"zip",
        c"terrain",
        c"furniture",
        c"roof",
        c"visibleOnly",
    ] {
        edit.set_flag(key, true);
    }
    Some(options)
}

/// The host owns this new options tree and releases it once.
#[no_mangle]
pub extern "C" fn model_options(command: i32) -> *mut Json {
    model_defaults(command).map_or(null_mut(), json::Owned::into_raw)
}

fn archive_model(o: PlanRef<'_>) -> bool {
    (o.is(c"format", c"obj") || o.is(c"format", c"dae")) && o.flag(c"zip")
}

unsafe fn model_size_ok(f: *mut c_void) -> bool {
    let pos: i64 = _ftelli64(f);
    return (ferror(f) == 0 && pos >= 0i64 && pos <= (MAX_MODEL_BYTES as i64));
}

fn extend_model(b: &mut ModelBounds, a: V3) {
    b.lo = V3 {
        x: fmin(b.lo.x, a.x),
        y: fmin(b.lo.y, a.y),
        z: fmin(b.lo.z, a.z),
    };
    b.hi = V3 {
        x: fmax(b.hi.x, a.x),
        y: fmax(b.hi.y, a.y),
        z: fmax(b.hi.z, a.z),
    };
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Finish {
    pub rgb: u32,
    pub map: i32,
    pub image: i32,
    pub opacity: f64,
    pub metal: f64,
    pub rough: f64,
    pub glow: u32,
    pub strength: f64,
    pub alpha: bool,
    pub first: i32,
    pub last: i32,
    pub start: i32,
    pub size: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ModelFace {
    pub p: [V3; 3],
    pub n: V3,
    pub uv: [V; 3],
    pub next: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Vertex {
    pub xyz: [f32; 3],
    pub n: [f32; 3],
    pub uv: [f32; 2],
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Piece {
    pub group: [i8; 192],
    pub origin: V3,
    pub material: i32,
    pub geometry: i32,
    pub mesh: i32,
    pub next: i32,
}
impl Default for Piece {
    fn default() -> Self {
        Self {
            group: [0; 192],
            origin: Default::default(),
            material: 0,
            geometry: 0,
            mesh: 0,
            next: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Geometry {
    pub key: u64,
    pub start: i32,
    pub n: i32,
    pub indices: i32,
    pub next: i32,
    pub offset: i32,
    pub first: i32,
    pub accessor: i32,
    pub textured: bool,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}
/// Scratch tables for welding one batch of faces, plus the lookups that
/// last for the whole model. Every table gets its full length in `new` and
/// is never resized, so an index that is out of range stops the export
/// instead of reaching other memory.
struct Work {
    /// Faces of the open batch, at most MESH_BATCH.
    faces: Vec<ModelFace>,
    v: Vec<Vertex>,
    index: Vec<u16>,
    slots: Vec<u16>,
    used: Vec<i32>,
    /// Finishes used by the open batch, in the order they first appeared.
    material: Vec<i32>,
    bytes: Vec<u8>,
    by_hash: Vec<i32>,
    paint: Vec<i32>,
}

impl Work {
    /// None when the memory is not available.
    fn new() -> Option<Self> {
        let corners: usize = 3 * MESH_BATCH as usize;
        let mut faces: Vec<ModelFace> = Vec::new();
        faces.try_reserve_exact(MESH_BATCH as usize).ok()?;
        let mut material: Vec<i32> = Vec::new();
        material.try_reserve_exact(MAX_FINISHES as usize).ok()?;
        Some(Self {
            faces,
            v: filled(Vertex::default(), corners)?,
            index: filled(0u16, corners)?,
            slots: filled(0u16, VERTEX_SLOTS as usize)?,
            used: filled(0i32, corners)?,
            material,
            bytes: filled(0u8, corners * (VERTEX_BYTES + INDEX_BYTES))?,
            by_hash: filled(0i32, MAX_PARTS as usize)?,
            paint: filled(0i32, 2 * MAX_FINISHES as usize)?,
        })
    }
}

/// One export in progress. The parts, shared geometry and finishes are
/// owned lists; `store` spools vertex data and encoded textures on disk.
struct Model<'a> {
    options: PlanRef<'a>,
    drawing: PlanEdit<'a>,
    book: SceneBook,
    bounds: ModelBounds,
    fail: bool,
    measuring: bool,
    skip: bool,
    textures: bool,
    terrain: bool,
    furniture: bool,
    roof: bool,
    cmd: i32,
    group: [i8; 192],
    source: *mut Json,
    /// None while only measuring bounds.
    work: Option<Work>,
    pieces: Vec<Piece>,
    geometry: Vec<Geometry>,
    finishes: Vec<Finish>,
    images: i32,
    store: MeshStore,
}

impl<'a> Model<'a> {
    fn new(options: PlanRef<'a>, drawing: PlanEdit<'a>, cmd: i32) -> Self {
        Self {
            options,
            drawing,
            book: SceneBook::default(),
            bounds: ModelBounds::default(),
            fail: false,
            measuring: false,
            skip: false,
            textures: false,
            terrain: false,
            furniture: false,
            roof: false,
            cmd,
            group: [0; 192],
            source: null_mut(),
            work: None,
            pieces: Vec::new(),
            geometry: Vec::new(),
            finishes: Vec::new(),
            images: 0,
            store: MeshStore::default(),
        }
    }
}

/// When hidden layers are included, the complete edit takes place on a
/// private copy. Neither the model nor its material references can outlive it.
fn with_model<R>(
    drawing: PlanEdit<'_>,
    options: PlanRef<'_>,
    command: i32,
    run: impl FnOnce(&mut Model<'_>) -> R,
) -> Option<R> {
    if options.option(c"visibleOnly", true) {
        return Some(run(&mut Model::new(options, drawing, command)));
    }
    let mut copy = drawing.view().duplicate()?;
    let mut plan = copy.edit();
    plan.replace_object(c"layers3d");
    for layer in [c"plumbing", c"hvac", c"framing"] {
        plan.field(c"layers3d").set_flag(layer, true);
    }
    let mut layers = plan.field(c"userLayers");
    for index in 0..layers.view().count() {
        layers.at(index).set_flag(c"visible3d", true);
    }
    let mut model = Model::new(options, plan, command);
    Some(run(&mut model))
}

/// Separate the material table exposed to the scene from the export
/// buffers. The scene updates the book between callbacks. A nested model
/// callback cannot create a second mutable reference to either one.
struct ModelSink<'m, 'p> {
    model: RefCell<&'m mut Model<'p>>,
    book: RefCell<SceneBook>,
    reentered: Cell<bool>,
}

impl<'m, 'p> ModelSink<'m, 'p> {
    fn new(model: &'m mut Model<'p>) -> Self {
        Self {
            book: RefCell::new(std::mem::take(&mut model.book)),
            model: RefCell::new(model),
            reentered: Cell::new(false),
        }
    }

    fn token(&self) -> *mut c_void {
        std::ptr::from_ref(self).cast_mut().cast()
    }

    fn update(&self, receive: impl FnOnce(&mut Model<'p>, &mut SceneBook)) {
        let (Ok(mut model), Ok(mut book)) =
            (self.model.try_borrow_mut(), self.book.try_borrow_mut())
        else {
            self.reentered.set(true);
            return;
        };
        if !self.reentered.get() && !model.fail {
            receive(&mut model, &mut book);
        }
    }

    fn finish(self) {
        let model = self.model.into_inner();
        model.book = self.book.into_inner();
        model.fail |= self.reentered.get();
    }
}

/// The characters of a fixed name field, up to its terminator.
fn c_text(name: &[i8]) -> &[i8] {
    let end: usize = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    &name[..end]
}

const HASH_BASIS: u64 = 14695981039346656037u64;

/// The bit pattern of a packed vertex, in memory order. Comparing these is
/// the same as comparing the raw bytes (so 0.0 and -0.0 stay distinct).
fn vertex_words(v: &Vertex) -> [u32; 8] {
    [
        v.xyz[0].to_bits(),
        v.xyz[1].to_bits(),
        v.xyz[2].to_bits(),
        v.n[0].to_bits(),
        v.n[1].to_bits(),
        v.n[2].to_bits(),
        v.uv[0].to_bits(),
        v.uv[1].to_bits(),
    ]
}

/// The in-memory bytes of a vertex run, without a raw pointer view.
fn vertex_stream(v: &[Vertex]) -> impl Iterator<Item = u8> + '_ {
    v.iter().flat_map(vertex_words).flat_map(u32::to_ne_bytes)
}

fn index_stream(index: &[u16]) -> impl Iterator<Item = u8> + '_ {
    index.iter().flat_map(|i| i.to_ne_bytes())
}

/// A temporary store bounded independently of the final model. Both
/// geometry and encoded images share it. Measurement opens no file.
#[derive(Default)]
struct MeshStore {
    file: Option<std::fs::File>,
    size: u64,
}

impl MeshStore {
    fn open(&mut self) -> bool {
        if self.file.is_none() {
            self.file = scratch_file();
        }
        self.file.is_some()
    }

    fn append(&mut self, bytes: &[u8]) -> Option<i32> {
        let end = self.size.checked_add(bytes.len() as u64)?;
        if end > MAX_MODEL_BYTES as u64 {
            return None;
        }
        let file = self.file.as_mut()?;
        file.seek(SeekFrom::Start(self.size)).ok()?;
        file.write_all(bytes).ok()?;
        let offset = self.size as i32;
        self.size = end;
        Some(offset)
    }

    /// Never expose an adjacent geometry or texture to a reader.
    fn section(&mut self, start: i32, length: usize) -> Option<std::io::Take<&mut std::fs::File>> {
        let pos = u64::try_from(start).ok()?;
        let len = length as u64;
        if pos.checked_add(len)? > self.size {
            return None;
        }
        let file = self.file.as_mut()?;
        file.seek(SeekFrom::Start(pos)).ok()?;
        Some(file.take(len))
    }

    fn matches(&mut self, start: i32, data: &[u8]) -> Option<bool> {
        let mut file = self.section(start, data.len())?;
        let mut buf = [0u8; 8192];
        for chunk in data.chunks(buf.len()) {
            let block = &mut buf[..chunk.len()];
            file.read_exact(block).ok()?;
            if block != chunk {
                return Some(false);
            }
        }
        Some(true)
    }
}

const VERTEX_BYTES: usize = 8 * size_of::<f32>();
const INDEX_BYTES: usize = size_of::<u16>();

fn read_geometry(store: &mut MeshStore, g: &Geometry, w: &mut Work) -> bool {
    let (Some(vertices), Some(indices)) = (
        w.v.get_mut(..g.n as usize),
        w.index.get_mut(..g.indices as usize),
    ) else {
        return false;
    };
    if vertices.is_empty() || indices.is_empty() || indices.len() % 3 != 0 {
        return false;
    }
    let split = vertices.len() * VERTEX_BYTES;
    let n = split + indices.len() * INDEX_BYTES;
    let Some(bytes) = w.bytes.get_mut(..n) else {
        return false;
    };
    let Some(mut source) = store.section(g.start, n) else {
        return false;
    };
    if source.read_exact(bytes).is_err() {
        return false;
    }
    let (points, faces) = bytes.split_at(split);
    for (vertex, words) in vertices
        .iter_mut()
        .zip(points.as_chunks::<VERTEX_BYTES>().0)
    {
        let values = words.as_chunks::<4>().0;
        let floats = vertex
            .xyz
            .iter_mut()
            .chain(vertex.n.iter_mut())
            .chain(vertex.uv.iter_mut());
        for (dest, word) in floats.zip(values) {
            *dest = f32::from_ne_bytes(*word);
        }
    }
    for (index, pair) in indices.iter_mut().zip(faces.as_chunks::<INDEX_BYTES>().0) {
        *index = u16::from_ne_bytes(*pair);
        if usize::from(*index) >= vertices.len() {
            return false;
        }
    }
    true
}

/// Store the packed vertex and index bytes once, even when several
/// placements share the same shape. Check equal hashes byte for byte.
fn store_geometry(
    store: &mut MeshStore,
    work: &mut Work,
    geometry: &mut Vec<Geometry>,
    g: &mut Geometry,
) -> Option<i32> {
    let vertices = work.v.get(..g.n as usize)?;
    let indices = work.index.get(..g.indices as usize)?;
    let len = vertices.len() * VERTEX_BYTES + indices.len() * INDEX_BYTES;
    let bytes = work.bytes.get_mut(..len)?;
    for (dest, byte) in bytes
        .iter_mut()
        .zip(vertex_stream(vertices).chain(index_stream(indices)))
    {
        *dest = byte;
    }
    g.key = crate::fnv64(HASH_BASIS, bytes.iter().copied());
    let slot = (g.key & ((MAX_PARTS - 1) as u64)) as usize;
    let mut i = work.by_hash[slot] - 1;
    while i >= 0 {
        let candidate = geometry.get(i as usize)?;
        if candidate.key == g.key
            && candidate.n == g.n
            && candidate.indices == g.indices
            && store.matches(candidate.start, bytes)?
        {
            return Some(i);
        }
        i = candidate.next;
    }
    g.start = store.append(bytes)?;
    g.next = work.by_hash[slot] - 1;
    let index = i32::try_from(geometry.len()).ok()?;
    geometry.push(*g);
    work.by_hash[slot] = index + 1;
    Some(index)
}

/// Returns the index of an identical vertex already in the batch, or adds
/// the vertex and grows the geometry bounds.
fn weld_vertex(w: &mut Work, g: &mut Geometry, vertex: Vertex) -> i32 {
    let words: [u32; 8] = vertex_words(&vertex);
    let hash: u64 = crate::fnv64(HASH_BASIS, words.iter().flat_map(|word| word.to_ne_bytes()));
    let mask: usize = (VERTEX_SLOTS - 1) as usize;
    let mut s: usize = ((hash ^ (hash >> 32)) as usize) & mask;
    while w.slots[s] != 0 {
        let i: usize = (w.slots[s] as usize) - 1;
        if vertex_words(&w.v[i]) == words {
            return i as i32;
        }
        s = (s + 1) & mask;
    }
    let index: i32 = g.n;
    g.n += 1;
    for k in 0..3 {
        let v0: f32 = vertex.xyz[k];
        if index == 0 || v0 < g.lo[k] {
            g.lo[k] = v0;
        }
        if index == 0 || v0 > g.hi[k] {
            g.hi[k] = v0;
        }
    }
    w.v[index as usize] = vertex;
    w.slots[s] = (index + 1) as u16;
    w.used[index as usize] = s as i32;
    return index;
}

/// Turns the open batch into parts: one per finish, each welded, spooled and
/// placed at its first vertex so equal shapes share one geometry.
fn flush_parts(m: &mut Model) {
    if m.fail {
        return;
    }
    let Some(w) = m.work.as_mut() else {
        return;
    };
    if w.faces.is_empty() {
        return;
    }
    for j in 0..w.material.len() {
        let color0: i32 = w.material[j];
        let Some(mat) = m.finishes.get_mut(color0 as usize) else {
            m.fail = true;
            return;
        };
        if m.pieces.len() >= MAX_PARTS as usize
            || mat.first < 0
            || mat.first as usize >= w.faces.len()
        {
            m.fail = true;
            return;
        }
        let mut g: Geometry = Geometry::default();
        let start: V3 = w.faces[mat.first as usize].p[0];
        let mut i: i32 = mat.first;
        while i >= 0 {
            let t: ModelFace = w.faces[i as usize];
            for c in 0..3 {
                let pos: V3 = plus(t.p[c], times(start, -1i32 as f64));
                let v0: Vertex = Vertex {
                    xyz: [pos.x as f32, pos.y as f32, pos.z as f32],
                    n: [t.n.x as f32, t.n.y as f32, t.n.z as f32],
                    uv: [t.uv[c].x as f32, t.uv[c].y as f32],
                };
                let corner: usize = g.indices as usize;
                g.indices += 1;
                let welded: u16 = weld_vertex(w, &mut g, v0) as u16;
                w.index[corner] = welded;
            }
            i = t.next;
        }
        mat.first = -1i32;
        mat.last = -1i32;
        for k in 0..g.n as usize {
            let slot: usize = w.used[k] as usize;
            w.slots[slot] = 0u16;
        }
        let Some(gi) = store_geometry(&mut m.store, w, &mut m.geometry, &mut g) else {
            m.fail = true;
            return;
        };
        m.pieces.push(Piece {
            group: m.group,
            origin: start,
            material: color0,
            geometry: gi,
            ..Default::default()
        });
    }
    w.material.clear();
    w.faces.clear();
}

/* The live renderer caches images for repeated drawing. An export needs
each image only once. Store the encoded PNG alongside the geometry and
release its pixels before preparing the next material. */

fn stage_texture(store: &mut MeshStore, book: &mut SceneBook, mat: &mut Finish) -> bool {
    let Some(map) = book.table().map(mat.map) else {
        return false;
    };
    let Some(pixels) = book.image(mat.map) else {
        return false;
    };
    mat.alpha = pixels.iter().any(|pixel| (pixel >> 24) != 255);
    let mut options = json::Owned::empty_object();
    options.edit().set_flag(c"alpha", mat.alpha);
    let Some(spec) = ImageSpec::new(map.width, map.height, options.view()) else {
        return false;
    };
    let ok = with_encoded_pixels(spec, pixels, |bytes| {
        let Some(start) = store.append(bytes) else {
            return false;
        };
        mat.start = start;
        mat.size = bytes.len() as i32;
        mat.size > 0
    });
    book.release_image(mat.map);
    ok
}

/// The finish for a colour and map, added on first use. Returns -1 when the
/// table is full or its texture cannot be staged.
unsafe fn finish_index(
    m: &mut Model,
    book: &mut SceneBook,
    rgb: u32,
    map: i32,
    glass: bool,
) -> i32 {
    let Some(w) = m.work.as_mut() else {
        return -1i32;
    };
    let mask: usize = (MAX_FINISHES * 2 - 1) as usize;
    let mut h: usize = ((((rgb.wrapping_mul(2654435761))
        ^ ((map.wrapping_add(1) as u32).wrapping_mul(65537)))
        ^ (if glass { 2161u32 } else { 0u32 })) as usize)
        & mask;
    while w.paint[h] != 0 {
        let i: i32 = w.paint[h] - 1;
        let Some(f) = m.finishes.get(i as usize) else {
            return -1i32;
        };
        if f.map == map && f.rgb == rgb && (map >= 0 || (f.opacity < 1.0f64) == glass) {
            return i;
        }
        h = (h + 1) & mask;
    }
    if m.finishes.len() >= MAX_FINISHES as usize {
        return -1i32;
    }
    let mut f: Finish = Finish {
        rgb: rgb,
        map: map,
        image: -1i32,
        opacity: if glass { 0.28f64 } else { 1.0f64 },
        rough: 0.85f64,
        first: -1i32,
        last: -1i32,
        ..Default::default()
    };
    if map >= 0 {
        let Some(t) = book.table().map(map) else {
            return -1;
        };
        f.opacity = t.opacity;
        if t.transmission > 0.01 && f.opacity > 0.9 {
            f.opacity *= 1. - 0.75 * t.transmission;
        }
        f.rough = t.rough;
        f.metal = t.metal;
        f.glow = t.light;
        f.strength = t.glow;
        if m.textures {
            // SAFETY: all map definitions come from this export's live
            // plan or frozen catalog. No table borrow crosses preparation.
            let source = PlanRef::from_raw(t.def).text(c"texture");
            let size = if source.to_bytes().starts_with(b"asset:") {
                1024
            } else {
                512
            };
            if book.prepare(map, m.drawing.as_mut_ptr(), size, false) {
                f.image = m.images;
                m.images += 1;
                if !stage_texture(&mut m.store, book, &mut f) {
                    return -1;
                }
            }
        }
    }
    let index: i32 = m.finishes.len() as i32;
    w.paint[h] = index + 1;
    m.finishes.push(f);
    return index;
}

unsafe extern "C" fn model_face(ctx: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: the scene calls us synchronously with the live shared
    // sink installed below. The sink checks for nested borrows.
    let Some(sink) = (unsafe { ctx.cast::<ModelSink>().as_ref() }) else {
        return;
    };
    // SAFETY: every native material refers to this scene's live library
    // or drawing. The scene does not edit its table during the callback.
    sink.update(|model, book| unsafe { record_face(model, book, a, b, c, rgb) });
}

/// # Safety
/// The caller keeps the definitions in this scene's material table live.
unsafe fn record_face(m: &mut Model, book: &mut SceneBook, a: V3, b: V3, c: V3, mut rgb: u32) {
    if m.fail || m.skip {
        return;
    }
    let n: V3 = normal3(
        plus(b, times(a, -1i32 as f64)),
        plus(c, times(a, -1i32 as f64)),
    );
    let n2: f64 = dot3(n, n);
    if n2 < 1e-16f64 {
        return;
    }
    if (!n2.is_finite()
        || !(dot3(a, a) + dot3(b, b) + dot3(c, c) < 1e+26f64)
        || m.bounds.triangles >= MAX_TRIANGLES)
    {
        m.fail = true;
        return;
    }
    if m.bounds.triangles == 0 {
        m.bounds.lo = a;
        m.bounds.hi = a;
    }
    m.bounds.triangles += 1;
    extend_model(&mut m.bounds, a);
    extend_model(&mut m.bounds, b);
    extend_model(&mut m.bounds, c);
    if m.measuring {
        return;
    }
    let mut glass: bool = (rgb & 2147483648u32) != 0u32;
    let mut map: i32 = -1i32;
    let mut card: bool = false;
    if let Some(finish) = book.table().finish(rgb) {
        map = finish.map;
        rgb = finish.rgb;
        if map >= 0 {
            glass = false;
        }
        let owner = PlanRef::from_raw(finish.owner);
        card = owner.field(c"props").is(c"render", c"image")
            && owner.text(c"catalogId").to_bytes().starts_with(b"plant-");
    }
    let index: i32 = finish_index(m, book, rgb & 16777215u32, map, glass);
    if index < 0 {
        m.fail = true;
        return;
    }
    let (Some(w), Some(f)) = (m.work.as_mut(), m.finishes.get_mut(index as usize)) else {
        m.fail = true;
        return;
    };
    let slot: i32 = w.faces.len() as i32;
    if f.first < 0 {
        w.material.push(index);
        f.first = slot;
    } else {
        w.faces[f.last as usize].next = slot;
    }
    f.last = slot;
    let textured: bool = f.image >= 0;
    let mut t: ModelFace = ModelFace {
        p: [a, b, c],
        n: times(n, 1.0f64 / sqrt(n2)),
        next: -1i32,
        ..Default::default()
    };
    if textured {
        let Some(material) = book.table().map(map) else {
            m.fail = true;
            return;
        };
        for i in 0..3 {
            t.uv[i] = if card {
                card_uv(t.p[i], t.n, a, b, c)
            } else {
                textures::map_uv(material, t.p[i], t.n)
            };
            if !(t.uv[i].x + t.uv[i].y).is_finite() {
                m.fail = true;
            }
        }
    }
    w.faces.push(t);
    if w.faces.len() == MESH_BATCH as usize {
        flush_parts(m);
    }
}

unsafe extern "C" fn model_glass(ctx: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    model_face(ctx, a, b, c, rgb | 2147483648u32);
}

fn site_layer_name(layer: &[u8]) -> bool {
    const PREFIX: [&[u8]; 10] = [
        b"terrain",
        b"site",
        b"ground",
        b"plants",
        b"landscap",
        b"hardscape",
        b"paving",
        b"driveway",
        b"lawn",
        b"fence",
    ];
    PREFIX.iter().any(|prefix| layer.starts_with(prefix))
}

fn furniture_layer_name(layer: &[u8]) -> bool {
    const NAMES: [&[u8]; 12] = [
        b"objects",
        b"furniture",
        b"cabinets",
        b"appliances",
        b"plumbing",
        b"electrical",
        b"lighting",
        b"hvac",
        b"fixtures",
        b"decor",
        b"fireplaces",
        b"millwork",
    ];
    NAMES.contains(&layer)
}

/// Replace characters outside the supported ASCII filename set.
fn safe_token(s: &mut [i8]) {
    for c in s.iter_mut() {
        if *c == 0 {
            break;
        }
        let byte: u8 = *c as u8;
        if !(byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.') {
            *c = 95 as i8;
        }
    }
}

fn model_group(floor: &CStr, label: &CStr) -> [i8; 192] {
    let mut group = [0; 192];
    let floor = if floor.is_empty() { c"House" } else { floor };
    let text = floor
        .to_bytes()
        .iter()
        .take(88)
        .copied()
        .chain([b'_'])
        .chain(label.to_bytes().iter().take(88).copied());
    for (dest, byte) in group.iter_mut().zip(text) {
        *dest = byte as i8;
    }
    safe_token(&mut group);
    group
}

unsafe extern "C" fn part_group(
    ctx: *mut c_void,
    level: *mut Json,
    owner: *mut Json,
    layer: *mut i8,
) {
    if layer.is_null() {
        return;
    }
    // SAFETY: the scene borrows its tag and optional nodes from the
    // current drawing for one synchronous call to the registered sink.
    let Some(sink) = (unsafe { ctx.cast::<ModelSink>().as_ref() }) else {
        return;
    };
    sink.update(|model, _| {
        let (level, owner, layer, library) = unsafe {
            (
                PlanRef::from_raw(level),
                PlanRef::from_raw(owner),
                CStr::from_ptr(layer),
                PlanRef::from_raw(scene_library().data),
            )
        };
        let item = !owner.text(c"catalogId").is_empty() && !owner.has(c"wallId");
        model.skip = if site_layer_name(layer.to_bytes()) {
            !model.terrain
        } else if layer.to_bytes().starts_with(b"roof") {
            !model.roof
        } else {
            (item || furniture_layer_name(layer.to_bytes())) && !model.furniture
        };
        if model.measuring || model.skip {
            return;
        }
        let plan = model.drawing.view();
        let key = if !owner.is_null() && plan.field(c"objectLayers").count() != 0 {
            let group = entity_location(plan, owner).map_or_else(
                || {
                    // SAFETY: only the editor can own a temporary room tag.
                    if on_editor_thread() && unsafe { automatic_room(owner.as_ptr().cast_mut()) } {
                        c"roomTags"
                    } else {
                        c""
                    }
                },
                |(key, _)| key,
            );
            assigned_layer(plan, group, owner, Some(layer)).unwrap_or(layer)
        } else {
            layer
        };
        let def = if let Some(id) = key
            .to_bytes_with_nul()
            .strip_prefix(b"user:")
            .and_then(|s| CStr::from_bytes_with_nul(s).ok())
        {
            plan.field(c"userLayers").find_id(id)
        } else {
            library.field(c"layers").find_id(key)
        };
        let label = def.text(c"name");
        let group = model_group(
            level.text(c"name"),
            if label.is_empty() { key } else { label },
        );
        let source = if item || owner.has(c"wallId") {
            owner.as_ptr().cast_mut()
        } else {
            null_mut()
        };
        if group != model.group || source != model.source {
            flush_parts(model);
        }
        model.source = source;
        model.group = group;
    });
}

/// # Safety
/// The editor grants exclusive synchronous scene generation and keeps
/// the scene library and its material definitions live through export.
unsafe fn build_model(m: &mut Model) {
    let o = m.options;
    m.terrain = o.option(c"terrain", true);
    m.furniture = o.option(c"furniture", true);
    m.roof = o.option(c"roof", true);
    let finishes = !m.measuring && m.cmd != STL_FILE;
    m.textures = matches!(m.cmd, GLB_FILE | GLTF_FILE | USDZ_FILE) || archive_model(o);
    let plan = m.drawing.as_mut_ptr();
    let skip_terrain = !m.terrain;
    let level = o.flag(c"currentFloorOnly").then(|| {
        m.drawing
            .view()
            .field(c"levels")
            .at(app().level.get())
            .id()
            .to_owned()
    });
    let sink = ModelSink::new(m);
    let mut scene = Scene {
        lib: scene_library(),
        plan,
        triangle: Triangle::new(model_face),
        user: sink.token(),
        ceilings: true,
        only_level: level
            .as_deref()
            .map_or(null_mut(), |name| name.as_ptr().cast_mut()),
        glass: Triangle::new(model_glass),
        // SceneBook is transparent over MaterialBook. The native scene
        // updates it only between calls to the sink, never during a borrow.
        book: if finishes {
            sink.book.as_ptr().cast()
        } else {
            null_mut()
        },
        skip_terrain,
        part: Some(part_group),
        ..Default::default()
    };
    // SAFETY: the stack sink and exclusive scene are live until return.
    // No reference to the export is used outside the sink during the call.
    unsafe { scene_build(&mut scene) };
    sink.finish();
    flush_parts(m);
    m.fail |= m.book.limited() || m.bounds.triangles == 0;
}

/// # Safety
/// Measure an editor-owned drawing with detached settings.
unsafe fn measure_model(options: PlanRef) -> (ModelBounds, bool) {
    // SAFETY: the active editor lends its plan for this synchronous build.
    let drawing = unsafe { PlanEdit::from_raw(plan()) };
    with_model(drawing, options, 0, |m| {
        m.measuring = true;
        unsafe { build_model(m) };
        (m.bounds, !m.fail)
    })
    .unwrap_or_default()
}

/// # Safety
/// The editor supplies readable options and writable bounds. Options
/// can belong to the plan, so copy them before starting the scene.
#[no_mangle]
pub unsafe extern "C" fn model_bounds(options: *mut Json, bounds: *mut ModelBounds) -> bool {
    if !on_editor_thread() || bounds.is_null() {
        return false;
    }
    let options = unsafe { PlanRef::from_raw(options) }
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let (value, ok) = unsafe { measure_model(options.view()) };
    unsafe { bounds.write(value) };
    ok
}

fn world_point(part: &Piece, p: &Vertex) -> V3 {
    return plus(
        part.origin,
        V3 {
            x: p.xyz[0] as f64,
            y: p.xyz[1] as f64,
            z: p.xyz[2] as f64,
        },
    );
}

fn model_scale(o: PlanRef<'_>) -> f64 {
    if o.is(c"format", c"stl") {
        let scale = o.text(c"scale");
        // SAFETY: atof only reads the terminated scale. Keep the format's
        // original handling of numeric prefixes and empty strings.
        return 25.4 / clamp(unsafe { atof(scale.as_ptr().cast_mut()) }, 1., 10000.);
    }
    1.0 / drawing_unit(o.text(c"units")).scale
}

unsafe fn flat_model(f: *mut c_void, m: &mut Model) -> bool {
    let stl: bool = m.cmd == STL_FILE;
    let studio: bool = m.cmd == STUDIO_FILE;
    let Some(w) = m.work.as_mut() else {
        return false;
    };
    let mut dxf = None;
    let mut ds: Option<Studio> = None;
    let scale: f64 = model_scale(m.options);
    let mut base: V3 = times(plus(m.bounds.lo, m.bounds.hi), 0.5f64);
    base.y = m.bounds.lo.y;
    if stl {
        let head: [u8; 80] = fixed_name("Open Architect, binary STL in millimeters");
        write_bytes(f, &head);
        write32(f, m.bounds.triangles as u32);
    } else if studio {
        ds = Studio::new();
        if ds.is_none() {
            return false;
        }
        chunk(f, 19789u16, 0u32);
        chunk(f, 2u16, 10u32);
        write32(f, 3u32);
        chunk(f, 15677u16, 0u32);
        chunk(f, 15678u16, 10u32);
        write32(f, 3u32);
        chunk(f, 256u16, 10u32);
        write_bytes(f, &1.0f32.to_ne_bytes());
    } else {
        let Some(writer) = DxfWriter::new(m.options) else {
            return false;
        };
        dxf = Some(writer);
    }
    let mut ok: bool = true;
    for part in &m.pieces {
        if !ok {
            break;
        }
        let g: Geometry = m.geometry[part.geometry as usize];
        let color0: u32 = m.finishes[part.material as usize].rgb;
        if !read_geometry(&mut m.store, &g, w) {
            ok = false;
            break;
        }
        if let Some(writer) = dxf.as_deref_mut() {
            let group = part.group.map(|byte| byte as u8);
            let label = std::ffi::CStr::from_bytes_until_nul(&group).unwrap_or(c"0");
            writer.select_layer(if label.is_empty() { c"0" } else { label });
        }
        for corner in w.index[..g.indices as usize].chunks_exact(3) {
            if !ok {
                break;
            }
            let mut q: [V3; 3] = [V3::default(); 3];
            for (point, id0) in q.iter_mut().zip(corner) {
                *point = world_point(part, &w.v[*id0 as usize]);
            }
            if let Some(writer) = dxf.as_deref_mut() {
                ok = writer.triangle(&q, color0);
                continue;
            }
            let n: [f32; 3] = w.v[corner[0] as usize].n;
            let mut data: [f32; 12] = [0.0; 12];
            data[0] = n[0];
            data[1] = -n[2];
            data[2] = n[1];
            for (k, point) in q.iter().enumerate() {
                let mut pt0: V3 = *point;
                if stl {
                    pt0 = plus(pt0, times(base, -1i32 as f64));
                    pt0.y = fmax(0.0f64, pt0.y);
                }
                data[3 * k + 3] = (pt0.x * scale) as f32;
                data[3 * k + 4] = ((-pt0.z) * scale) as f32;
                data[3 * k + 5] = (pt0.y * scale) as f32;
            }
            if stl {
                let mut record: [u8; 48] = [0; 48];
                for (slot, value) in record.chunks_exact_mut(4).zip(data) {
                    slot.copy_from_slice(&value.to_ne_bytes());
                }
                ok = write_bytes(f, &record);
                write16(f, 0u16);
            } else if let Some(ds) = ds.as_mut() {
                let mut xyz: [f32; 9] = [0.0; 9];
                xyz.copy_from_slice(&data[3..]);
                ds.batch.push(StudioFace { rgb: color0, xyz });
                if ds.batch.len() == STUDIO_BATCH as usize {
                    ok = studio_flush(ds, f);
                }
            } else {
                ok = false;
            }
        }
        ok = ok && model_size_ok(f);
    }
    if let Some(writer) = dxf {
        return ok && writer.finish(f);
    }
    if let Some(ds) = ds.as_mut() {
        ok = ok && studio_flush(ds, f);
        let end: i32 = ftell(f);
        if !ok || end < 42 || end > MAX_MODEL_BYTES || fseek(f, 2, 0) != 0 {
            return false;
        }
        write32(f, end as u32);
        if fseek(f, 18, 0) != 0 {
            return false;
        }
        write32(f, (end as u32) - 16u32);
        ok = fseek(f, 0, 2) == 0;
    }
    return ok && model_size_ok(f);
}

#[derive(Copy, Clone)]
struct Entry {
    pub name: [i8; 260],
    pub crc: u32,
    pub size: u32,
    pub offset: u32,
}
impl Default for Entry {
    fn default() -> Self {
        Self {
            name: [0; 260],
            crc: 0,
            size: 0,
            offset: 0,
        }
    }
}

/// The text encoders still write CRT streams. Each stream owns its
/// delete-on-close file and is rewound before it is read by the archive.
struct ModelStream(std::ptr::NonNull<c_void>);

impl ModelStream {
    fn new() -> Option<Self> {
        std::ptr::NonNull::new(scratch_stream()).map(Self)
    }

    /// Lend the stream to a synchronous encoder. The encoder must not close it.
    fn raw(&mut self) -> *mut c_void {
        self.0.as_ptr()
    }

    fn rewind_for_archive(&mut self) -> Option<usize> {
        let file = self.raw();
        // SAFETY: the encoder has returned its exclusive borrow. Rewinding
        // completes the write before any read begins on this update stream.
        let length = unsafe { _ftelli64(file) };
        if !(1..=i64::from(MAX_MODEL_BYTES)).contains(&length) {
            return None;
        }
        if unsafe { ferror(file) != 0 || fseek(file, 0, 0) != 0 } {
            return None;
        }
        Some(length as usize)
    }
}

impl Read for ModelStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let file = self.raw();
        // SAFETY: the destination has exactly this many initialized bytes.
        // fread never retains the buffer. The stream stays open for this call.
        let n = unsafe { fread(buf.as_mut_ptr().cast(), 1, buf.len(), file) };
        if n < buf.len() && unsafe { ferror(file) } != 0 {
            return Err(std::io::Error::other("Could not read model data"));
        }
        Ok(n)
    }
}

impl Drop for ModelStream {
    fn drop(&mut self) {
        // SAFETY: only this owner closes the stream.
        unsafe {
            fclose(self.raw());
        }
    }
}

struct Archive<'a> {
    out: &'a NativeOutput,
    entries: Vec<Entry>,
    limit: usize,
    crc: [u32; 256],
}

impl<'a> Archive<'a> {
    fn new(out: &'a NativeOutput, images: i32) -> Option<Self> {
        let limit = usize::try_from(images).ok()?.checked_add(2)?;
        if limit > MAX_FINISHES as usize + 2 {
            return None;
        }
        Some(Self {
            out,
            entries: Vec::with_capacity(limit),
            limit,
            crc: crc_table(),
        })
    }

    fn position(&self) -> Option<u32> {
        let n = self.out.position()?;
        (n <= i64::from(MAX_MODEL_BYTES)).then_some(n as u32)
    }

    fn text(&mut self, name: &[u8], data: &mut ModelStream) -> Option<()> {
        let length = data.rewind_for_archive()?;
        self.add(name, data, length)
    }

    fn add(&mut self, name: &[u8], mut source: impl Read, length: usize) -> Option<()> {
        let offset = self.position()?;
        if length == 0
            || length > MAX_MODEL_BYTES as usize - offset as usize
            || self.entries.len() >= self.limit
        {
            return None;
        }
        let mut entry = Entry {
            size: length as u32,
            offset,
            ..Default::default()
        };
        if !entry_name(&mut entry, name) {
            return None;
        }
        let header = zip_header_bytes(&entry, false);
        let end = offset as usize + header.len() + length;
        if end > MAX_MODEL_BYTES as usize {
            return None;
        }
        self.out.bytes(&header);
        let mut crc = u32::MAX;
        let mut buffer = [0u8; 8192];
        let mut left = length;
        while left > 0 {
            let n = left.min(buffer.len());
            let chunk = &mut buffer[..n];
            source.read_exact(chunk).ok()?;
            self.out.bytes(chunk);
            if !self.out.ok() {
                return None;
            }
            crc = crc_update(&self.crc, crc, chunk);
            left -= n;
        }
        entry.crc = !crc;
        if !self.out.seek(i64::from(offset)) {
            return None;
        }
        self.out.bytes(&zip_header_bytes(&entry, false));
        if !self.out.seek(end as i64) {
            return None;
        }
        self.entries.push(entry);
        Some(())
    }

    fn finish(self) -> Option<()> {
        let count = u16::try_from(self.entries.len()).ok()?;
        let offset = self.position()?;
        for entry in &self.entries {
            self.out.bytes(&zip_header_bytes(entry, true));
        }
        let size = self.position()?.checked_sub(offset)?;
        let mut end = Vec::with_capacity(22);
        put32(&mut end, 0x06054b50);
        put32(&mut end, 0);
        put16(&mut end, count);
        put16(&mut end, count);
        put32(&mut end, size);
        put32(&mut end, offset);
        put16(&mut end, 0);
        self.out.bytes(&end);
        self.position()?;
        Some(())
    }
}

fn crc_table() -> [u32; 256] {
    let mut table: [u32; 256] = [0; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut x: u32 = i as u32;
        for _ in 0..8 {
            x = (x >> 1) ^ (if (x & 1u32) != 0 { 3988292384u32 } else { 0u32 });
        }
        *slot = x;
    }
    table
}

fn crc_update(table: &[u32; 256], crc: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(crc, |crc, byte| {
        (crc >> 8) ^ table[((crc ^ (*byte as u32)) & 255u32) as usize]
    })
}

/// Stores a name in an entry. False when it does not fit with a terminator.
fn entry_name(e: &mut Entry, name: &[u8]) -> bool {
    if name.len() >= e.name.len() {
        return false;
    }
    e.name = [0; 260];
    for (slot, byte) in e.name.iter_mut().zip(name) {
        *slot = *byte as i8;
    }
    true
}

/// A local or central zip header. Local headers carry padding so the stored
/// data starts on a 64 byte boundary.
fn zip_header_bytes(e: &Entry, central: bool) -> Vec<u8> {
    let length: usize = e.name.iter().position(|c| *c == 0).unwrap_or(e.name.len());
    let name: u16 = length as u16;
    let extra: u16 = if central {
        0
    } else {
        (4u32 + ((64u32 - (e.offset.wrapping_add(34u32 + (name as u32)) & 63u32)) & 63u32)) as u16
    };
    let mut out: Vec<u8> = Vec::with_capacity(46 + length + extra as usize);
    put32(&mut out, if central { 33639248u32 } else { 67324752u32 });
    if central {
        put16(&mut out, 20u16);
    }
    put16(&mut out, 20u16);
    put16(&mut out, 2048u16);
    put16(&mut out, 0u16);
    put16(&mut out, 0u16);
    put16(&mut out, 33u16);
    put32(&mut out, e.crc);
    put32(&mut out, e.size);
    put32(&mut out, e.size);
    put16(&mut out, name);
    put16(&mut out, extra);
    if central {
        put16(&mut out, 0u16);
        put16(&mut out, 0u16);
        put16(&mut out, 0u16);
        put32(&mut out, 0u32);
        put32(&mut out, e.offset);
    }
    out.extend(e.name[..length].iter().map(|c| *c as u8));
    if extra != 0 {
        put16(&mut out, 6534u16);
        put16(&mut out, extra - 4);
        out.resize(out.len() + (extra as usize) - 4, 0u8);
    }
    out
}

unsafe fn export_obj(obj: *mut c_void, mtl: *mut c_void, m: &mut Model, library: *mut i8) -> bool {
    fprintf(
        obj,
        c"# Open Architect, %s, Y up\n".as_ptr().cast_mut(),
        drawing_unit(m.options.text(c"units")).id.as_ptr(),
    );
    if !mtl.is_null() {
        fprintf(obj, c"mtllib %s\n".as_ptr().cast_mut(), library);
        {
            let mut i: i32 = 0;
            while i < (m.finishes.len() as i32) {
                {
                    let f: &Finish = &m.finishes[i as usize];
                    let c: u32 = if f.image >= 0 { 16777215u32 } else { f.rgb };
                    let spec: f64 = 0.04f64 + 0.96f64 * f.metal;
                    fprintf(mtl, c"newmtl mat%d\nKa 0.15 0.15 0.15\nKd %.6g %.6g %.6g\nKs %.6g %.6g %.6g\nNs %.6g\nd %.6g\nillum 2\n".as_ptr().cast_mut(), i,  (((c >> 16) &  255u32 ) as f64) / 255.0f64 ,  (((c >> 8) &  255u32 ) as f64) / 255.0f64 ,  ((c &  255u32 ) as f64) / 255.0f64 , spec, spec, spec,   (1.0f64 - f.rough) * (1.0f64 - f.rough)  * 1000.0f64 , f.opacity);
                    if f.strength > 0.0f64 {
                        fprintf(
                            mtl,
                            c"Ke %.6g %.6g %.6g\n".as_ptr().cast_mut(),
                            linear(f.glow >> 16) * f.strength,
                            linear(f.glow >> 8) * f.strength,
                            linear(f.glow) * f.strength,
                        );
                    }
                    if f.image >= 0 {
                        fprintf(
                            mtl,
                            c"map_Kd textures/t%d.png\n".as_ptr().cast_mut(),
                            f.image,
                        );
                    }
                    fputc(10, mtl);
                }
                i += 1;
            }
        }
        if !model_size_ok(mtl) {
            return false;
        }
    }
    let mut first: i32 = 1;
    let mut tex: i32 = 1;
    let scale: f64 = model_scale(m.options);
    let Some(w) = m.work.as_mut() else {
        return false;
    };
    {
        let mut i: i32 = 0;
        while i < (m.pieces.len() as i32) {
            {
                let piece: &Piece = &m.pieces[i as usize];
                let mat: &Finish = &m.finishes[piece.material as usize];
                let g: Geometry = m.geometry[piece.geometry as usize];
                if !read_geometry(&mut m.store, &g, w) {
                    return false;
                }
                fprintf(
                    obj,
                    c"o %s_%d\ng %s\n".as_ptr().cast_mut(),
                    piece.group.as_ptr(),
                    i,
                    piece.group.as_ptr(),
                );
                if !mtl.is_null() {
                    fprintf(obj, c"usemtl mat%d\n".as_ptr().cast_mut(), piece.material);
                }
                {
                    let mut j: i32 = 0;
                    while j < g.n {
                        {
                            let v0: &Vertex = &w.v[j as usize];
                            let p: V3 = times(world_point(piece, v0), scale);
                            fprintf(
                                obj,
                                c"v %.11g %.11g %.11g".as_ptr().cast_mut(),
                                p.x,
                                p.y,
                                p.z,
                            );
                            if mtl.is_null() {
                                fprintf(
                                    obj,
                                    c" %.6g %.6g %.6g".as_ptr().cast_mut(),
                                    (((mat.rgb >> 16) & 255u32) as f64) / 255.0f64,
                                    (((mat.rgb >> 8) & 255u32) as f64) / 255.0f64,
                                    ((mat.rgb & 255u32) as f64) / 255.0f64,
                                );
                            }
                            fprintf(
                                obj,
                                c"\nvn %.9g %.9g %.9g\n".as_ptr().cast_mut(),
                                v0.n[0] as f64,
                                v0.n[1] as f64,
                                v0.n[2] as f64,
                            );
                            if mat.image >= 0 {
                                fprintf(
                                    obj,
                                    c"vt %.9g %.9g\n".as_ptr().cast_mut(),
                                    v0.uv[0] as f64,
                                    1.0f64 - (v0.uv[1] as f64),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < g.indices {
                        {
                            fputc(102, obj);
                            {
                                let mut k: i32 = 0;
                                while k < 3 {
                                    {
                                        let id0: i32 = w.index[(j + k) as usize] as i32;
                                        let v0: i32 = first + id0;
                                        if mat.image >= 0 {
                                            fprintf(
                                                obj,
                                                c" %d/%d/%d".as_ptr().cast_mut(),
                                                v0,
                                                tex + id0,
                                                v0,
                                            );
                                        } else {
                                            fprintf(obj, c" %d//%d".as_ptr().cast_mut(), v0, v0);
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            fputc(10, obj);
                        }
                        j += 3;
                    }
                }
                first += g.n;
                if mat.image >= 0 {
                    tex += g.n;
                }
                if !model_size_ok(obj) {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn collada_source(f: *mut c_void, v: &[Vertex], i: i32, column: i32) {
    let n: i32 = v.len() as i32;
    let suffix: *mut i8 = if column == 0 {
        c"xyz".as_ptr().cast_mut()
    } else {
        (if column == 1 {
            c"normal".as_ptr().cast_mut()
        } else {
            c"uv".as_ptr().cast_mut()
        })
    };
    let stride: i32 = if column == 2 { 2 } else { 3 };
    fprintf(
        f,
        c"<source id=\"g%d-%s\"><float_array id=\"g%d-%s-a\" count=\"%d\">"
            .as_ptr()
            .cast_mut(),
        i,
        suffix,
        i,
        suffix,
        n * stride,
    );
    {
        let mut j: i32 = 0;
        while j < n {
            {
                let v0: &Vertex = &v[j as usize];
                let p: [f32; 3] = if column != 0 { v0.n } else { v0.xyz };
                if column == 2 {
                    fprintf(
                        f,
                        c"%.9g %.9g ".as_ptr().cast_mut(),
                        v0.uv[0] as f64,
                        1.0f64 - (v0.uv[1] as f64),
                    );
                } else {
                    fprintf(
                        f,
                        c"%.9g %.9g %.9g ".as_ptr().cast_mut(),
                        p[0] as f64,
                        p[1] as f64,
                        p[2] as f64,
                    );
                }
            }
            j += 1;
        }
    }
    fprintf(f, c"</float_array><technique_common><accessor source=\"#g%d-%s-a\" count=\"%d\" stride=\"%d\">".as_ptr().cast_mut(), i, suffix, n, stride);
    {
        let mut k: i32 = 0;
        while k < stride {
            fprintf(
                f,
                c"<param name=\"%c\" type=\"float\"/>".as_ptr().cast_mut(),
                (if column == 2 { b"ST\0" } else { b"XYZ" })[k as usize] as i32,
            );
            k += 1;
        }
    }
    fputs(
        c"</accessor></technique_common></source>\n"
            .as_ptr()
            .cast_mut(),
        f,
    );
}

unsafe fn collada(f: *mut c_void, m: &mut Model) -> bool {
    fputs(c"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\"><asset><contributor><authoring_tool>Open Architect</authoring_tool></contributor>".as_ptr().cast_mut(), f);
    let mut now: _SYSTEMTIME = _SYSTEMTIME::default();
    GetSystemTime(&raw mut now);
    let mut stamp: [i8; 48] = [0; 48];
    snprintf(
        &raw mut stamp as *mut i8,
        size_of::<[i8; 48]>(),
        c"%04u-%02u-%02uT%02u:%02u:%02uZ".as_ptr().cast_mut(),
        now.wYear as i32,
        now.wMonth as i32,
        now.wDay as i32,
        now.wHour as i32,
        now.wMinute as i32,
        now.wSecond as i32,
    );
    fprintf(f, c"<created>%s</created><modified>%s</modified><unit name=\"inch\" meter=\"0.0254\"/><up_axis>Y_UP</up_axis></asset>\n".as_ptr().cast_mut(),   &raw mut stamp  as *mut i8 ,   &raw mut stamp  as *mut i8 );
    if m.images != 0 {
        fputs(c"<library_images>".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < m.images {
                fprintf(
                    f,
                    c"<image id=\"img%d\"><init_from>textures/t%d.png</init_from></image>"
                        .as_ptr()
                        .cast_mut(),
                    i,
                    i,
                );
                i += 1;
            }
        }
        fputs(c"</library_images>\n".as_ptr().cast_mut(), f);
    }
    fputs(c"<library_effects>\n".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (m.finishes.len() as i32) {
            {
                let mat: &Finish = &m.finishes[i as usize];
                fprintf(
                    f,
                    c"<effect id=\"effect%d\"><profile_COMMON>"
                        .as_ptr()
                        .cast_mut(),
                    i,
                );
                if mat.image >= 0 {
                    fprintf(f, c"<newparam sid=\"surface\"><surface type=\"2D\"><init_from>img%d</init_from></surface></newparam><newparam sid=\"sampler\"><sampler2D><source>surface</source></sampler2D></newparam>".as_ptr().cast_mut(), mat.image);
                }
                fputs(c"<technique sid=\"common\"><phong>".as_ptr().cast_mut(), f);
                if mat.strength > 0.0f64 {
                    fprintf(
                        f,
                        c"<emission><color>%.6g %.6g %.6g 1</color></emission>"
                            .as_ptr()
                            .cast_mut(),
                        linear(mat.glow >> 16) * mat.strength,
                        linear(mat.glow >> 8) * mat.strength,
                        linear(mat.glow) * mat.strength,
                    );
                }
                fputs(c"<diffuse>".as_ptr().cast_mut(), f);
                if mat.image >= 0 {
                    fputs(
                        c"<texture texture=\"sampler\" texcoord=\"UVMap\"/>"
                            .as_ptr()
                            .cast_mut(),
                        f,
                    );
                } else {
                    fprintf(
                        f,
                        c"<color>%.8g %.8g %.8g 1</color>".as_ptr().cast_mut(),
                        linear(mat.rgb >> 16),
                        linear(mat.rgb >> 8),
                        linear(mat.rgb),
                    );
                }
                let spec: f64 = 0.04f64 + 0.96f64 * mat.metal;
                fprintf(f, c"</diffuse><specular><color>%.6g %.6g %.6g 1</color></specular><shininess><float>%.6g</float></shininess>".as_ptr().cast_mut(), spec, spec, spec,  128.0f64 * (1.0f64 - mat.rough) );
                if mat.opacity < 1.0f64 {
                    fprintf(f, c"<transparent opaque=\"A_ONE\"><color>1 1 1 1</color></transparent><transparency><float>%.6g</float></transparency>".as_ptr().cast_mut(), mat.opacity);
                }
                fputs(c"</phong></technique><extra><technique profile=\"GOOGLEEARTH\"><double_sided>1</double_sided></technique></extra></profile_COMMON></effect>\n".as_ptr().cast_mut(), f);
            }
            i += 1;
        }
    }
    fputs(
        c"</library_effects><library_materials>\n"
            .as_ptr()
            .cast_mut(),
        f,
    );
    {
        let mut i: i32 = 0;
        while i < (m.finishes.len() as i32) {
            fprintf(f, c"<material id=\"mat%d\" name=\"mat%d\"><instance_effect url=\"#effect%d\"/></material>\n".as_ptr().cast_mut(), i, i, i);
            i += 1;
        }
    }
    fputs(
        c"</library_materials><library_geometries>\n"
            .as_ptr()
            .cast_mut(),
        f,
    );
    let Some(w) = m.work.as_mut() else {
        return false;
    };
    {
        let mut i: i32 = 0;
        while i < (m.geometry.len() as i32) {
            {
                let g: &Geometry = &m.geometry[i as usize];
                if !read_geometry(&mut m.store, g, w) {
                    return false;
                }
                fprintf(f, c"<geometry id=\"g%d\"><mesh>\n".as_ptr().cast_mut(), i);
                {
                    let mut k: i32 = 0;
                    while k < (if m.images != 0 { 3 } else { 2 }) {
                        collada_source(f, &w.v[..g.n as usize], i, k);
                        k += 1;
                    }
                }
                fprintf(f, c"<vertices id=\"v%d\"><input semantic=\"POSITION\" source=\"#g%d-xyz\"/></vertices><triangles count=\"%d\" material=\"surface\"><input semantic=\"VERTEX\" source=\"#v%d\" offset=\"0\"/><input semantic=\"NORMAL\" source=\"#g%d-normal\" offset=\"0\"/>".as_ptr().cast_mut(), i, i,  g.indices / 3 , i, i);
                if m.images != 0 {
                    fprintf(
                        f,
                        c"<input semantic=\"TEXCOORD\" source=\"#g%d-uv\" offset=\"0\" set=\"0\"/>"
                            .as_ptr()
                            .cast_mut(),
                        i,
                    );
                }
                fputs(c"<p>".as_ptr().cast_mut(), f);
                {
                    let mut j: i32 = 0;
                    while j < g.indices {
                        fprintf(f, c"%u ".as_ptr().cast_mut(), w.index[j as usize] as i32);
                        j += 1;
                    }
                }
                fputs(
                    c"</p></triangles></mesh></geometry>\n".as_ptr().cast_mut(),
                    f,
                );
                if !model_size_ok(f) {
                    return false;
                }
            }
            i += 1;
        }
    }
    fputs(
        c"</library_geometries><library_visual_scenes><visual_scene id=\"House\">\n"
            .as_ptr()
            .cast_mut(),
        f,
    );
    {
        let mut i: i32 = 0;
        while i < (m.pieces.len() as i32) {
            {
                let piece: &Piece = &m.pieces[i as usize];
                let p: V3 = piece.origin;
                fprintf(f, c"<node id=\"part%d\" name=\"%s_%d\"><translate>%.12g %.12g %.12g</translate><instance_geometry url=\"#g%d\"><bind_material><technique_common><instance_material symbol=\"surface\" target=\"#mat%d\">".as_ptr().cast_mut(), i,   piece.group.as_ptr() , i,  p .x,  p .y,  p .z, piece.geometry, piece.material);
                if m.finishes[piece.material as usize].image >= 0 {
                    fputs(c"<bind_vertex_input semantic=\"UVMap\" input_semantic=\"TEXCOORD\" input_set=\"0\"/>".as_ptr().cast_mut(), f);
                }
                fputs(c"</instance_material></technique_common></bind_material></instance_geometry></node>\n".as_ptr().cast_mut(), f);
            }
            i += 1;
        }
    }
    fputs(c"</visual_scene></library_visual_scenes><scene><instance_visual_scene url=\"#House\"/></scene></COLLADA>".as_ptr().cast_mut(), f);
    return model_size_ok(f);
}

unsafe fn align_four(f: *mut c_void, pad: i32) -> bool {
    let mut pos: i32 = ftell(f);
    if pos < 0 {
        return false;
    }
    while (pos % 4) != 0 {
        fputc(pad, f);
        pos += 1;
    }
    return model_size_ok(f);
}

fn copy_range(out: &NativeOutput, mut source: impl Read, mut left: usize) -> bool {
    let mut buffer = [0u8; 8192];
    while left > 0 {
        let n = left.min(buffer.len());
        let chunk = &mut buffer[..n];
        if source.read_exact(chunk).is_err() {
            return false;
        }
        out.bytes(chunk);
        if !out.ok() {
            return false;
        }
        left -= n;
    }
    true
}

unsafe fn gltf_data(bin: *mut c_void, m: &mut Model) -> bool {
    let mut meshes: i32 = 0;
    for i in 0..m.pieces.len() {
        let material: i32 = m.pieces[i].material;
        let g: &mut Geometry = &mut m.geometry[m.pieces[i].geometry as usize];
        g.textured |= m.finishes[material as usize].image >= 0;
        let mut k: i32 = g.first - 1;
        while k >= 0 && m.pieces[k as usize].material != material {
            k = m.pieces[k as usize].next;
        }
        if k >= 0 {
            m.pieces[i].mesh = m.pieces[k as usize].mesh;
        } else {
            m.pieces[i].mesh = meshes;
            meshes += 1;
            m.pieces[i].next = g.first - 1;
            g.first = (i as i32) + 1;
        }
    }
    let Some(w) = m.work.as_mut() else {
        return false;
    };
    let mut accessor: i32 = 0;
    // One buffer holds each geometry's bytes, so it is written in one call.
    let mut packed: Vec<u8> = Vec::new();
    for g in m.geometry.iter_mut() {
        if !read_geometry(&mut m.store, g, w) {
            return false;
        }
        g.offset = ftell(bin);
        g.accessor = accessor;
        accessor += if g.textured { 4 } else { 3 };
        let words: usize = if g.textured { 8 } else { 6 };
        packed.clear();
        for (j, vertex) in w.v[..g.n as usize].iter().enumerate() {
            let mut v0: Vertex = *vertex;
            for k in 0..3 {
                v0.xyz[k] = ((v0.xyz[k] as f64) * 0.0254f64) as f32;
                if j == 0 || v0.xyz[k] < g.lo[k] {
                    g.lo[k] = v0.xyz[k];
                }
                if j == 0 || v0.xyz[k] > g.hi[k] {
                    g.hi[k] = v0.xyz[k];
                }
            }
            for word in &vertex_words(&v0)[..words] {
                packed.extend_from_slice(&word.to_ne_bytes());
            }
        }
        packed.extend(index_stream(&w.index[..g.indices as usize]));
        if !write_bytes(bin, &packed) || !align_four(bin, 0) {
            return false;
        }
    }
    for mat in m.finishes.iter_mut() {
        if mat.image < 0 {
            continue;
        }
        let Some(data) = m.store.section(mat.start, mat.size as usize) else {
            return false;
        };
        mat.start = ftell(bin);
        // SAFETY: the binary output stays open while we copy this texture.
        let copied =
            unsafe { NativeOutput::with(bin, |out| copy_range(out, data, mat.size as usize)) };
        if copied != Some(true) || !align_four(bin, 0) {
            return false;
        }
    }
    return model_size_ok(bin);
}

unsafe fn send_buffer(f: *mut c_void, bin: *mut c_void, base64: bool) -> bool {
    if fseek(bin, 0, 0) != 0 {
        return false;
    }
    let mut block: [u8; 6144] = [0; 6144];
    let mut encoded: [i8; 8193] = [0; 8193];
    let mut n: usize = 0;
    while ({
        let value = fread(
            (&raw mut block as *mut u8) as *mut c_void,
            1usize,
            size_of::<[u8; 6144]>(),
            bin,
        );
        n = value;
        value
    } > 0usize)
    {
        if base64 {
            let mut size: u32 = (((size_of::<[i8; 8193]>() / size_of::<i8>()) as i32) as u32);
            if CryptBinaryToStringA(
                &raw mut block as *mut u8,
                n as u32,
                (1 | 1073741824) as u32,
                &raw mut encoded as *mut i8,
                &raw mut size,
            ) == 0
                || fwrite(
                    (&raw mut encoded as *mut i8) as *mut c_void,
                    1usize,
                    size as usize,
                    f,
                ) != (size as usize)
            {
                return false;
            }
        } else if fwrite((&raw mut block as *mut u8) as *mut c_void, 1usize, n, f) != n {
            return false;
        }
        if !model_size_ok(f) {
            return false;
        }
    }
    return ferror(bin) == 0;
}

unsafe fn gltf_material(f: *mut c_void, m: &Model, i: i32) {
    let t: &Finish = &m.finishes[i as usize];
    let def = m.book.table().definition(t.map);
    let name: *mut i8 = text(def, c"name".as_ptr().cast_mut());
    if ((*name as i32) != 0 && strlen(name) < 512usize) {
        let j: *mut Json = string_value(name);
        let s: *mut i8 = encode(j);
        fprintf(f, c"{\"name\":%s,".as_ptr().cast_mut(), s);
        free(s as *mut c_void);
        drop(j);
    } else {
        fprintf(f, c"{\"name\":\"Color %06X\",".as_ptr().cast_mut(), t.rgb);
    }
    fputs(c"\"doubleSided\":true,".as_ptr().cast_mut(), f);
    if ((t.alpha as i32) != 0 || t.opacity < 1.0f64) {
        fputs(c"\"alphaMode\":\"BLEND\",".as_ptr().cast_mut(), f);
    }
    if t.strength > 0.0f64 {
        let a: f64 = fmin(1.0f64, t.strength);
        fprintf(
            f,
            c"\"emissiveFactor\":[%.7g,%.7g,%.7g],".as_ptr().cast_mut(),
            a * linear(t.glow >> 16),
            a * linear(t.glow >> 8),
            a * linear(t.glow),
        );
    }
    fputs(c"\"pbrMetallicRoughness\":{".as_ptr().cast_mut(), f);
    if t.image >= 0 {
        fprintf(
            f,
            c"\"baseColorTexture\":{\"index\":%d},".as_ptr().cast_mut(),
            t.image,
        );
    }
    let c: u32 = if t.image >= 0 { 16777215u32 } else { t.rgb };
    fprintf(f, c"\"baseColorFactor\":[%.9g,%.9g,%.9g,%.7g],\"metallicFactor\":%.7g,\"roughnessFactor\":%.7g}}".as_ptr().cast_mut(), linear( c >> 16 ), linear( c >> 8 ), linear(c), t.opacity, t.metal, t.rough);
}

unsafe fn gltf_output(f: *mut c_void, bin: *mut c_void, m: &mut Model) -> bool {
    let glb: bool = m.cmd == GLB_FILE;
    if !gltf_data(bin, m) {
        return false;
    }
    let bytes: i32 = ftell(bin);
    if glb {
        write32(f, 1179937895u32);
        write32(f, 2u32);
        write32(f, 0u32);
        write32(f, 0u32);
        write32(f, 1313821514u32);
    }
    fputs(c"{\"asset\":{\"version\":\"2.0\",\"generator\":\"Open Architect\"},\"scene\":0,\"scenes\":[{\"nodes\":[0]}],\"nodes\":[{\"name\":\"House\",\"children\":[".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (m.pieces.len() as i32) {
            fprintf(
                f,
                c"%s%d".as_ptr().cast_mut(),
                if i != 0 {
                    c",".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
                i + 1,
            );
            i += 1;
        }
    }
    fputs(c"]}".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (m.pieces.len() as i32) {
            {
                let p: &Piece = &m.pieces[i as usize];
                let t: V3 = times(p.origin, 0.0254f64);
                fprintf(
                    f,
                    c",{\"name\":\"%s_%d\",\"mesh\":%d,\"translation\":[%.12g,%.12g,%.12g]}"
                        .as_ptr()
                        .cast_mut(),
                    p.group.as_ptr(),
                    i,
                    p.mesh,
                    t.x,
                    t.y,
                    t.z,
                );
            }
            i += 1;
        }
    }
    fputs(c"],\"meshes\":[".as_ptr().cast_mut(), f);
    let mut next: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle3: while i < (m.pieces.len() as i32) {
            {
                let p: &Piece = &m.pieces[i as usize];
                if p.mesh != next {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                next += 1;
                let g: &Geometry = &m.geometry[p.geometry as usize];
                let n: i32 = g.accessor;
                fprintf(
                    f,
                    c"%s{\"primitives\":[{\"attributes\":{\"POSITION\":%d,\"NORMAL\":%d"
                        .as_ptr()
                        .cast_mut(),
                    if i != 0 {
                        c",".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    n,
                    n + 1,
                );
                if g.textured {
                    fprintf(f, c",\"TEXCOORD_0\":%d".as_ptr().cast_mut(), n + 2);
                }
                fprintf(
                    f,
                    c"},\"indices\":%d,\"material\":%d}]}".as_ptr().cast_mut(),
                    n + (if (g.textured as i32) != 0 { 3 } else { 2 }),
                    p.material,
                );
            }
            i += 1;
        }
    }
    fputs(c"],\"materials\":[".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (m.finishes.len() as i32) {
            {
                if i != 0 {
                    fputc(44, f);
                }
                gltf_material(f, m, i);
            }
            i += 1;
        }
    }
    if m.images != 0 {
        fputs(c"],\"textures\":[".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < m.images {
                fprintf(
                    f,
                    c"%s{\"source\":%d}".as_ptr().cast_mut(),
                    if i != 0 {
                        c",".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    i,
                );
                i += 1;
            }
        }
        fputs(c"],\"images\":[".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < m.images {
                fprintf(
                    f,
                    c"%s{\"bufferView\":%d,\"mimeType\":\"image/png\"}"
                        .as_ptr()
                        .cast_mut(),
                    if i != 0 {
                        c",".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    2 * (m.geometry.len() as i32) + i,
                );
                i += 1;
            }
        }
    }
    fputs(c"],\"accessors\":[".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (m.geometry.len() as i32) {
            {
                let g: &Geometry = &m.geometry[i as usize];
                let view: i32 = 2 * i;
                fprintf(f, c"%s{\"bufferView\":%d,\"componentType\":5126,\"count\":%d,\"type\":\"VEC3\",\"min\":[%.9g,%.9g,%.9g],\"max\":[%.9g,%.9g,%.9g]},{\"bufferView\":%d,\"byteOffset\":12,\"componentType\":5126,\"count\":%d,\"type\":\"VEC3\"},".as_ptr().cast_mut(),  if  i != 0  { c",".as_ptr().cast_mut() } else { c"".as_ptr().cast_mut() } , view, g.n,   g.lo[0]  as f64 ,   g.lo[1]  as f64 ,   g.lo[2]  as f64 ,   g.hi[0]  as f64 ,   g.hi[1]  as f64 ,   g.hi[2]  as f64 , view, g.n);
                if g.textured {
                    fprintf(f, c"{\"bufferView\":%d,\"byteOffset\":24,\"componentType\":5126,\"count\":%d,\"type\":\"VEC2\"},".as_ptr().cast_mut(), view, g.n);
                }
                fprintf(
                    f,
                    c"{\"bufferView\":%d,\"componentType\":5123,\"count\":%d,\"type\":\"SCALAR\"}"
                        .as_ptr()
                        .cast_mut(),
                    view + 1,
                    g.indices,
                );
            }
            i += 1;
        }
    }
    fputs(c"],\"bufferViews\":[".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (m.geometry.len() as i32) {
            {
                let g: &Geometry = &m.geometry[i as usize];
                let stride: i32 = if (g.textured as i32) != 0 { 32 } else { 24 };
                let size: i32 = g.n * stride;
                fprintf(f, c"%s{\"buffer\":0,\"byteOffset\":%d,\"byteLength\":%d,\"byteStride\":%d,\"target\":34962},{\"buffer\":0,\"byteOffset\":%d,\"byteLength\":%d,\"target\":34963}".as_ptr().cast_mut(),  if  i != 0  { c",".as_ptr().cast_mut() } else { c"".as_ptr().cast_mut() } , g.offset, size, stride,  g.offset + size ,  2 * g.indices );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (m.finishes.len() as i32) {
            {
                let mat: &Finish = &m.finishes[i as usize];
                if mat.image >= 0 {
                    fprintf(
                        f,
                        c",{\"buffer\":0,\"byteOffset\":%ld,\"byteLength\":%ld}"
                            .as_ptr()
                            .cast_mut(),
                        mat.start,
                        mat.size,
                    );
                }
            }
            i += 1;
        }
    }
    fprintf(
        f,
        c"],\"buffers\":[{\"byteLength\":%ld".as_ptr().cast_mut(),
        bytes,
    );
    if !glb {
        fputs(
            c",\"uri\":\"data:application/octet-stream;base64,"
                .as_ptr()
                .cast_mut(),
            f,
        );
        if !send_buffer(f, bin, true) {
            return false;
        }
        fputc(34, f);
    }
    fputs(c"}]}".as_ptr().cast_mut(), f);
    if glb {
        if !align_four(f, 32) {
            return false;
        }
        let json: i32 = ftell(f) - 20;
        write32(f, bytes as u32);
        write32(f, 5130562u32);
        if !send_buffer(f, bin, false) {
            return false;
        }
        let end: i32 = ftell(f);
        if fseek(f, 8, 0) != 0 {
            return false;
        }
        write32(f, end as u32);
        write32(f, json as u32);
        if fseek(f, 0, 2) != 0 {
            return false;
        }
    }
    return model_size_ok(f);
}

unsafe fn usd_material(f: *mut c_void, mat: &Finish, id0: i32) {
    fprintf(f, c"def Material \"Mat%d\" {\n token outputs:surface.connect = </House/Looks/Mat%d/Surface.outputs:surface>\n def Shader \"Surface\" {\n  uniform token info:id = \"UsdPreviewSurface\"\n  float inputs:metallic = %.7g\n  float inputs:roughness = %.7g\n".as_ptr().cast_mut(), id0, id0, mat.metal, mat.rough);
    if mat.image < 0 {
        fprintf(
            f,
            c"  color3f inputs:diffuseColor = (%.8g,%.8g,%.8g)\n"
                .as_ptr()
                .cast_mut(),
            linear(mat.rgb >> 16),
            linear(mat.rgb >> 8),
            linear(mat.rgb),
        );
    } else {
        fprintf(
            f,
            c"  color3f inputs:diffuseColor.connect = </House/Looks/Mat%d/Color.outputs:rgb>\n"
                .as_ptr()
                .cast_mut(),
            id0,
        );
    }
    if mat.alpha {
        fprintf(
            f,
            c"  float inputs:opacity.connect = </House/Looks/Mat%d/Color.outputs:a>\n"
                .as_ptr()
                .cast_mut(),
            id0,
        );
    } else if mat.opacity < 1.0f64 {
        fprintf(
            f,
            c"  float inputs:opacity = %.7g\n".as_ptr().cast_mut(),
            mat.opacity,
        );
    }
    if mat.strength > 0.0f64 {
        fprintf(
            f,
            c"  color3f inputs:emissiveColor = (%.8g,%.8g,%.8g)\n"
                .as_ptr()
                .cast_mut(),
            linear(mat.glow >> 16) * mat.strength,
            linear(mat.glow >> 8) * mat.strength,
            linear(mat.glow) * mat.strength,
        );
    }
    fputs(c"  token outputs:surface\n }\n".as_ptr().cast_mut(), f);
    if mat.image >= 0 {
        fprintf(f, c" def Shader \"UV\" {\n  uniform token info:id = \"UsdPrimvarReader_float2\"\n  string inputs:varname = \"st\"\n  float2 outputs:result\n }\n def Shader \"Color\" {\n  uniform token info:id = \"UsdUVTexture\"\n  asset inputs:file = @textures/t%d.png@\n  token inputs:sourceColorSpace = \"sRGB\"\n  token inputs:wrapS = \"repeat\"\n  token inputs:wrapT = \"repeat\"\n  float2 inputs:st.connect = </House/Looks/Mat%d/UV.outputs:result>\n  float4 inputs:scale = (1,1,1,%.7g)\n  float3 outputs:rgb\n  float outputs:a\n }\n".as_ptr().cast_mut(), mat.image, id0, mat.opacity);
    }
    fputs(c"}\n".as_ptr().cast_mut(), f);
}

unsafe fn usd_shape(f: *mut c_void, store: &mut MeshStore, g: &Geometry, w: &mut Work) -> bool {
    if !read_geometry(store, g, w) {
        return false;
    }
    fputs(c" uniform token subdivisionScheme = \"none\"\n uniform bool doubleSided = true\n int[] faceVertexCounts = [".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < g.indices {
            fputs(
                if i != 0 {
                    c",3".as_ptr().cast_mut()
                } else {
                    c"3".as_ptr().cast_mut()
                },
                f,
            );
            i += 3;
        }
    }
    fputs(c"]\n int[] faceVertexIndices = [".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < g.indices {
            fprintf(
                f,
                c"%s%u".as_ptr().cast_mut(),
                if i != 0 {
                    c",".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
                w.index[i as usize] as i32,
            );
            i += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                fputs(
                    if k != 0 {
                        c"]\n normal3f[] normals = [".as_ptr().cast_mut()
                    } else {
                        c"]\n point3f[] points = [".as_ptr().cast_mut()
                    },
                    f,
                );
                let s: f64 = if k != 0 { 1.0f64 } else { 0.0254f64 };
                {
                    let mut i: i32 = 0;
                    while i < g.n {
                        {
                            let p: [f32; 3] = if k != 0 {
                                w.v[i as usize].n
                            } else {
                                w.v[i as usize].xyz
                            };
                            fprintf(
                                f,
                                c"%s(%.9g,%.9g,%.9g)".as_ptr().cast_mut(),
                                if i != 0 {
                                    c",".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                                s * (p[0] as f64),
                                s * (p[1] as f64),
                                s * (p[2] as f64),
                            );
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    fputs(c"] (interpolation = \"vertex\")\n".as_ptr().cast_mut(), f);
    if g.textured {
        fputs(c" texCoord2f[] primvars:st = [".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < g.n {
                {
                    let t: [f32; 2] = w.v[i as usize].uv;
                    fprintf(
                        f,
                        c"%s(%.9g,%.9g)".as_ptr().cast_mut(),
                        if i != 0 {
                            c",".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        t[0] as f64,
                        1.0f64 - (t[1] as f64),
                    );
                }
                i += 1;
            }
        }
        fputs(c"] (interpolation = \"vertex\")\n".as_ptr().cast_mut(), f);
    }
    return model_size_ok(f);
}

unsafe fn usd_model(f: *mut c_void, m: &mut Model) -> bool {
    let Some(w) = m.work.as_mut() else {
        return false;
    };
    fputs(c"#usda 1.0\n(\n defaultPrim = \"House\"\n metersPerUnit = 1\n upAxis = \"Y\"\n)\ndef Xform \"House\" {\ndef Scope \"Looks\" {\n".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (m.finishes.len() as i32) {
            usd_material(f, &m.finishes[i as usize], i);
            i += 1;
        }
    }
    fputs(c"}\n".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (m.pieces.len() as i32) {
            {
                let p: &Piece = &m.pieces[i as usize];
                if m.finishes[p.material as usize].image >= 0 {
                    m.geometry[p.geometry as usize].textured = true;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (m.pieces.len() as i32) {
            {
                let p: &Piece = &m.pieces[i as usize];
                let mat: &Finish = &m.finishes[p.material as usize];
                let g: &mut Geometry = &mut m.geometry[p.geometry as usize];
                let t: V3 = times(p.origin, 0.0254f64);
                fprintf(f, c"def Xform \"Part%d\" (\n displayName = \"%s\"\n prepend apiSchemas = [\"MaterialBindingAPI\"]\n) {\n double3 xformOp:translate = (%.12g,%.12g,%.12g)\n uniform token[] xformOpOrder = [\"xformOp:translate\"]\n rel material:binding = </House/Looks/Mat%d>\n".as_ptr().cast_mut(), i,   p.group.as_ptr() ,  t .x,  t .y,  t .z, p.material);
                if g.first != 0 {
                    fprintf(f, c" def Mesh \"Shape\" (\n  prepend references = </House/Part%d/Shape>\n ) {\n".as_ptr().cast_mut(),  g.first - 1 );
                } else {
                    fputs(c" def Mesh \"Shape\" {\n".as_ptr().cast_mut(), f);
                    if !usd_shape(f, &mut m.store, g, w) {
                        return false;
                    }
                    g.first = i + 1;
                }
                fprintf(f, c"  color3f[] primvars:displayColor = [(%.8g,%.8g,%.8g)] (interpolation = \"constant\")\n }\n}\n".as_ptr().cast_mut(), linear( mat.rgb >> 16 ), linear( mat.rgb >> 8 ), linear(mat.rgb));
            }
            i += 1;
        }
    }
    fputs(c"}\n".as_ptr().cast_mut(), f);
    return model_size_ok(f);
}

/// # Safety
/// The model owns its drawing, library and geometry. Text encoders borrow
/// each private scratch stream synchronously, without closing it.
unsafe fn zip_model(out: &NativeOutput, m: &mut Model, stem: &CStr) -> Option<()> {
    let mut archive = Archive::new(out, m.images)?;
    let mut file = ModelStream::new()?;
    let stem = stem.to_str().ok()?;
    let mut library = None;
    let main_name = match m.cmd {
        USDZ_FILE => {
            if !unsafe { usd_model(file.raw(), m) } {
                return None;
            }
            String::from("House.usda")
        }
        OBJ_FILE => {
            let mut stream = ModelStream::new()?;
            let name = std::ffi::CString::new(format!("{stem}.mtl")).ok()?;
            if !unsafe { export_obj(file.raw(), stream.raw(), m, name.as_ptr().cast_mut()) } {
                return None;
            }
            library = Some((name, stream));
            format!("{stem}.obj")
        }
        _ => {
            if !unsafe { collada(file.raw(), m) } {
                return None;
            }
            format!("{stem}.dae")
        }
    };
    archive.text(main_name.as_bytes(), &mut file)?;
    if let Some((name, mut stream)) = library {
        archive.text(name.to_bytes(), &mut stream)?;
    }
    for material in m.finishes.iter().filter(|mat| mat.image >= 0) {
        let name = format!("textures/t{}.png", material.image);
        let length = usize::try_from(material.size).ok()?;
        let source = m.store.section(material.start, length)?;
        archive.add(name.as_bytes(), source, length)?;
    }
    archive.finish()
}

/// Index of the first unit after the last path separator.
fn filename_start(path: &[u16]) -> usize {
    path.iter()
        .rposition(|c| *c == 92u16 || *c == 47u16)
        .map_or(0, |i| i + 1)
}

/// Borrows a NUL terminated wide string, without its terminator.
unsafe fn wide_units<'a>(path: *mut u16) -> &'a [u16] {
    // SAFETY: the caller passes a readable, NUL terminated wide string that
    // is not written while the slice is in use.
    unsafe { std::slice::from_raw_parts(path, wcslen(path)) }
}

unsafe fn filename_part(path: *mut u16) -> *mut u16 {
    return path.add(filename_start(wide_units(path)));
}

/// Where the ".obj" extension starts, when the path can take a ".mtl" twin.
fn companion_split(path: &[u16]) -> Option<usize> {
    const OBJ: [u16; 4] = [46, 111, 98, 106];
    let base: usize = filename_start(path);
    let dot: usize = base + path[base..].iter().rposition(|c| *c == 46u16)?;
    let extension: &[u16] = &path[dot..];
    let lower = |c: u16| if (65..=90).contains(&c) { c + 32 } else { c };
    if path.len() > 32730usize
        || extension.len() != OBJ.len()
        || !extension.iter().zip(OBJ).all(|(a, b)| lower(*a) == b)
    {
        return None;
    }
    Some(dot)
}

/// The material file path for an OBJ path, with its terminator.
fn companion_units(path: &[u16]) -> Option<Vec<u16>> {
    let dot: usize = companion_split(path)?;
    let mut name: Vec<u16> = Vec::with_capacity(dot + 5);
    name.extend_from_slice(&path[..dot]);
    name.extend_from_slice(&[46u16, 109, 116, 108, 0]);
    Some(name)
}

unsafe fn companion_name(out: *mut u16, path: *mut u16) -> bool {
    let Some(name) = companion_units(wide_units(path)) else {
        return false;
    };
    // SAFETY: callers pass a 32768 unit path buffer and the name is at most
    // 32731 units. The source slice is no longer borrowed here.
    unsafe { std::ptr::copy(name.as_ptr(), out, name.len()) };
    return true;
}

/* Publish the two Wavefront files together. If installing the second file
fails, put the previous material file back before returning the error. */

unsafe fn obj_pair(obj: *mut c_void, tmp: *mut u16, path: *mut u16, m: &mut Model) -> bool {
    // Three zero filled path buffers in one block: the material file, its
    // staged copy and the backup of the file it replaces.
    const UNITS: usize = 32768;
    let mut paths: Vec<u16> = vec![0u16; 3 * UNITS];
    let (name, rest) = paths.split_at_mut(UNITS);
    let (stage, previous) = rest.split_at_mut(UNITS);
    let name: *mut u16 = name.as_mut_ptr();
    let stage: *mut u16 = stage.as_mut_ptr();
    let previous: *mut u16 = previous.as_mut_ptr();
    let mut leaf: [i8; 1024] = [0; 1024];
    let mut ok: bool = ((companion_name(name, path) as i32) != 0
        && WideCharToMultiByte(
            65001u32,
            0u32,
            filename_part(name),
            -1i32,
            &raw mut leaf as *mut i8,
            (size_of::<[i8; 1024]>() as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) > 0);
    let mtl: *mut c_void = (if (ok as i32) != 0 {
        saving(name, stage)
    } else {
        null_mut::<c_void>()
    });
    let created: bool = mtl != null_mut::<c_void>();
    if !mtl.is_null() {
        ok = close_output(mtl, export_obj(obj, mtl, m, &raw mut leaf as *mut i8));
    } else {
        ok = false;
    }
    ok = close_output(obj, ok);
    let mut backed: bool = false;
    let mut installed: bool = false;
    if (ok as i32) != 0
        && m.options.flag(c"replaceMaterial")
        && GetFileAttributesW(name) != (-1i32 as u32)
    {
        wcscpy(previous, stage);
        wcscpy(wcsrchr(previous, 46u16), wide_ptr!(".old"));
        ok = (GetFileAttributesW(name) & (((16 | 1) | 1024) as u32)) == 0
            && MoveFileExW(name, previous, 8u32) != 0;
        backed = ok;
    }
    if ok {
        installed = MoveFileExW(stage, name, 8u32) != 0;
    }
    ok = (installed as i32) != 0 && MoveFileExW(tmp, path, (8 | 1) as u32) != 0;
    if !ok {
        if installed {
            DeleteFileW(name);
        } else if created {
            DeleteFileW(stage);
        }
        if backed {
            MoveFileExW(previous, name, 8u32);
        }
        DeleteFileW(tmp);
    } else if backed {
        DeleteFileW(previous);
    }

    return ok;
}

unsafe fn write_scene(f: *mut c_void, m: &mut Model, path: *mut u16) -> bool {
    if (archive_model(m.options) as i32) != 0 || m.cmd == USDZ_FILE {
        let base: *mut u16 = filename_part(path);
        let ext: *mut u16 = wcsrchr(base, 46u16);
        let mut name: [i8; 256] = [0; 256];
        let n: i32 = WideCharToMultiByte(
            65001u32,
            0u32,
            base,
            if !ext.is_null() {
                (ext.offset_from(base) as i32)
            } else {
                (wcslen(base) as i32)
            },
            &raw mut name as *mut i8,
            240,
            null_mut::<i8>(),
            null_mut::<i32>(),
        );
        name[n as usize] = 0 as i8;
        safe_token(&mut name);
        let stem = if n == 0 { c"House" } else { fixed_cstr(&name) };
        // SAFETY: this export has exclusive access to the output and scene.
        return unsafe { NativeOutput::with(f, |out| zip_model(out, m, stem).is_some()) }
            == Some(true);
    }
    if m.cmd == GLB_FILE || m.cmd == GLTF_FILE {
        let Some(mut bin) = ModelStream::new() else {
            return false;
        };
        return unsafe { gltf_output(f, bin.raw(), m) };
    }
    if m.cmd == DAE_FILE {
        return collada(f, m);
    }
    if m.cmd == OBJ_FILE {
        return export_obj(f, null_mut::<c_void>(), m, null_mut::<i8>());
    }
    return flat_model(f, m);
}

/// # Safety
/// The caller grants access to the editor's live plan, supplies readable
/// options or null and a terminated destination. Both can belong to the plan.
#[no_mangle]
pub unsafe extern "C" fn save_model(path: *mut u16, options: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    // SAFETY: detach names and options before borrowing the drawing.
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let Some(options) = (unsafe { PlanRef::from_raw(options) }).duplicate() else {
        return false;
    };
    unsafe { export_scene_file(&path, options.view()) }
}

/// # Safety
/// Write the active scene on the editor thread with detached options.
pub(crate) unsafe fn export_scene_file(filename: &DrawingPath, options: PlanRef) -> bool {
    let Some(format) = model_format(options) else {
        return false;
    };
    // SAFETY: only this synchronous export can use the current drawing.
    let drawing = unsafe { PlanEdit::from_raw(plan()) };
    with_model(drawing, options, format.command, |m| unsafe {
        save_scene(filename, m)
    })
    .unwrap_or(false)
}

/// # Safety
/// Model owns the current scene, and the host keeps its library live.
unsafe fn save_scene(filename: &DrawingPath, m: &mut Model) -> bool {
    let path = filename.as_ptr();
    let mut out = FileOutput::default();
    let f = begin_output(&mut out, path);
    if f.is_null() {
        return false;
    }
    m.work = Work::new();
    if m.work.is_some() && m.store.open() {
        build_model(m);
    } else {
        m.fail = true;
    }
    let ok: bool;
    let ext: *mut u16 = wcsrchr(filename_part(path), 46u16);
    if !m.fail
        && m.cmd == OBJ_FILE
        && !archive_model(m.options)
        && !ext.is_null()
        && _wcsicmp(ext, wide_ptr!(".obj")) == 0
    {
        ok = obj_pair(f, out.temp, path, m);
        free(out.temp as *mut c_void);
    } else {
        ok = end_output(&raw mut out, !m.fail && write_scene(f, m, path));
    }
    return ok;
}

struct ModelDialog {
    base: json::Owned,
    source: DrawingMark,
    measured: std::cell::Cell<Option<(u32, Option<ModelBounds>)>>,
}

fn model_controls(floor: &std::ffi::CStr, available: bool) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields.add(wide_str!("Format"),c"format",wide_str!("Model format"),CHOICE).options(c"glb=Binary glTF (.glb)|gltf=glTF with embedded textures (.gltf)|dae=COLLADA (.dae)|obj=Wavefront OBJ + MTL|3ds=3D Studio (.3ds)|dxf=AutoCAD 3D DWG/DXF|stl=STL for 3D printing|usdz=USDZ for AR Quick Look");
    fields
        .add(
            wide_str!("Format"),
            c"units",
            wide_str!("OBJ, 3DS and CAD units"),
            CHOICE,
        )
        .options(c"m=Meters|cm=Centimeters|mm=Millimeters|in=Inches|ft=Feet");
    fields
        .add(
            wide_str!("Format"),
            c"scale",
            wide_str!("STL print scale"),
            CHOICE,
        )
        .options(c"1=Full size (1:1)|24=1:24|48=1:48|50=1:50|96=1:96|100=1:100|200=1:200");
    fields
        .add(
            wide_str!("Format"),
            c"zip",
            wide_str!("ZIP with textures (OBJ, DAE)"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        wide_str!("Format"),
        c"dwg",
        if available {
            wide_str!("Save as DWG (ODA)")
        } else {
            wide_str!("DWG (needs ODA)")
        },
        CHECK_BOX,
    );
    fields.add(wide_str!("Format"),c"dwgVersion",wide_str!("DWG version"),CHOICE).options(c"ACAD2018=AutoCAD 2018|ACAD2013=AutoCAD 2013|ACAD2010=AutoCAD 2010|ACAD2007=AutoCAD 2007|ACAD2004=AutoCAD 2004|ACAD2000=AutoCAD 2000");
    fields
        .add(
            wide_str!("Format"),
            c"_zip",
            wide_str!("Without ZIP"),
            READ_FIELD,
        )
        .options(c"OBJ + MTL or DAE, colors only.");
    fields
        .add(
            wide_str!("Include"),
            c"terrain",
            wide_str!("Terrain, site and plants"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Include"),
            c"furniture",
            wide_str!("Furniture, fixtures, cabinets"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(wide_str!("Include"), c"roof", wide_str!("Roof"), CHECK_BOX)
        .initial(1.);
    fields
        .add(
            wide_str!("Include"),
            c"visibleOnly",
            wide_str!("Visible 3D layers only"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        wide_str!("Include"),
        c"currentFloorOnly",
        wide_str!("Current floor only"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Include"),
            c"_floor",
            wide_str!("Current floor"),
            READ_FIELD,
        )
        .options(floor);
    fields
}

fn geometry_mask(options: PlanRef) -> u32 {
    [
        c"terrain",
        c"furniture",
        c"roof",
        c"visibleOnly",
        c"currentFloorOnly",
    ]
    .iter()
    .enumerate()
    .fold(0, |mask, (i, key)| mask | ((options.flag(key) as u32) << i))
}

fn dimensions_hint(drawing: PlanRef, options: PlanRef, bounds: Option<ModelBounds>) -> Vec<u16> {
    let Some(bounds) = bounds else {
        return wide_str!("No 3D geometry to export with these settings.").to_vec();
    };
    let size = plus(bounds.hi, times(bounds.lo, -1.));
    let label = if options.is(c"format", c"stl") {
        let mm = times(size, model_scale(options));
        format!(
            "Print size   {:.1} x {:.1} x {:.1} mm high",
            mm.x, mm.z, mm.y
        )
    } else {
        format!(
            "{} x {} x {} high    {} triangles",
            plan_length_text(drawing, size.x),
            plan_length_text(drawing, size.z),
            plan_length_text(drawing, size.y),
            bounds.triangles
        )
    };
    label.encode_utf16().take(255).chain([0]).collect()
}

unsafe extern "C" fn model_edit(h: *mut c_void, edits: *mut Json, user: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, edits, user) else {
        return;
    };
    let Some(state) = InspectorContext::<ModelDialog>::lookup(user) else {
        return;
    };
    if !state.source.current() {
        ui.allow_accept(false);
        return;
    }
    let Some(draft) = ui.draft(state.base.view()) else {
        return;
    };
    let mask = geometry_mask(draft.view());
    let bounds = match state.measured.get() {
        Some((prev, value)) if prev == mask => value,
        _ => {
            // SAFETY: the live editor owns this scene. Settings and output
            // are private to this one synchronous measurement.
            let (bounds, valid) = unsafe { measure_model(draft.view()) };
            if !state.source.current() || !ui.active() {
                return;
            }
            let result = valid.then_some(bounds);
            state.measured.set(Some((mask, result)));
            result
        }
    };
    let options = draft.view();
    // SAFETY: finish all drawing reads before sending control messages.
    let hint = dimensions_hint(unsafe { PlanRef::from_raw(plan()) }, options, bounds);
    let dxf = options.is(c"format", c"dxf");
    let obj = options.is(c"format", c"obj");
    ui.enable(c"units", obj || dxf || options.is(c"format", c"3ds"));
    ui.enable(c"scale", options.is(c"format", c"stl"));
    ui.enable(c"zip", obj || options.is(c"format", c"dae"));
    ui.enable(c"dwg", dxf);
    ui.enable(c"dwgVersion", dxf && options.flag(c"dwg"));
    ui.hint(&hint);
    ui.allow_accept(bounds.is_some() && state.source.current());
}

fn companion_path(path: &DrawingPath) -> Option<DrawingPath> {
    let name = companion_units(path.units())?;
    DrawingPath::new(wide_content(&name))
}

fn replacement_prompt(material: &DrawingPath) -> Vec<u16> {
    "Replace the existing material file "
        .encode_utf16()
        .chain(path_leaf(material.units()).iter().copied().take(900))
        .chain(" as well?".encode_utf16())
        .chain([0])
        .collect()
}

/// # Safety
/// Own the live editor and allow modal windows. All options and paths
/// must remain private to this export, including while a prompt is open.
unsafe fn choose_model_path(
    mut options: json::Owned,
    converter: Option<DrawingPath>,
    source: DrawingMark,
) -> bool {
    let Some(format) = model_format(options.view()) else {
        return false;
    };
    let dwg = format.command == DXF3D_FILE && options.view().flag(c"dwg");
    let zip = archive_model(options.view());
    if dwg && converter.is_none() {
        // SAFETY: a static terminated message on the editor thread.
        unsafe {
            notice(wide_ptr!(
                "DWG requires ODA File Converter. Install it in Program Files or export a 3D DXF."
            ))
        };
        return true;
    }
    let (ext, filter) = if dwg {
        ("dwg", "AutoCAD drawing (*.dwg)\0*.dwg\0")
    } else if zip {
        ("zip", "Model and textures (*.zip)\0*.zip\0")
    } else {
        (format.extension, format.filter)
    };
    let extension: Vec<_> = format!(".{ext}").encode_utf16().collect();
    let Some(name) = export_name(&DrawingPath::current(&app()), c"", c"3D", &extension) else {
        return false;
    };
    // SAFETY: the file picker owns its copy of the suggestion.
    let Some(path) = (unsafe { choose_file(name.units(), true, ext, filter) }) else {
        return true;
    };
    if !source.current() {
        return true;
    }
    if !zip && format.command == OBJ_FILE {
        let Some(material) = companion_path(&path) else {
            return false;
        };
        if material.exists() {
            let mut text = replacement_prompt(&material);
            // SAFETY: local terminated text lives through the synchronous prompt.
            let replace = unsafe {
                native_prompt(
                    app().main.get(),
                    text.as_mut_ptr(),
                    wide_ptr!("Export 3D Model"),
                    4 | 48 | 256,
                )
            } == 6;
            if !replace || !source.current() {
                return true;
            }
            options.edit().set_flag(c"replaceMaterial", true);
        }
    }
    let _cursor = WaitCursor::enter();
    if !source.current() {
        return true;
    }
    // SAFETY: we rechecked the drawing after all prompts. The names
    // and detached options stay live throughout synchronous export.
    if dwg {
        converter
            .as_ref()
            .is_some_and(|exe| unsafe { encode_dwg(exe, &path, &mut options) })
    } else {
        unsafe { export_scene_file(&path, options.view()) }
    }
}

/// # Safety
/// The editor thread owns the active plan and may open modal prompts.
#[no_mangle]
pub unsafe extern "C" fn export_model(command: i32) -> bool {
    use std::rc::Rc;
    thread_local! {
        static OPTIONS: std::cell::RefCell<Option<json::Owned>> = const {std::cell::RefCell::new(None)};
    }
    let Some(source) = DrawingMark::capture() else {
        return false;
    };
    let saved =
        OPTIONS.with_borrow(|slot| slot.as_ref().and_then(|value| value.view().duplicate()));
    let Some(mut options) = saved.or_else(|| model_defaults(command)) else {
        return false;
    };
    if let Some(format) = MODEL_FORMATS.iter().find(|f| f.command == command) {
        options.edit().set_text(c"format", format.name);
    }
    let converter = installed_converter();
    if !source.current() {
        return true;
    }
    // SAFETY: copy the current floor name before the inspector opens.
    let floor = unsafe { PlanRef::from_raw(floor_data()) }.text(c"name");
    let mut fields = model_controls(floor, converter.is_some());
    let Some(base) = options.view().duplicate() else {
        return false;
    };
    let state = Rc::new(ModelDialog {
        base,
        source,
        measured: std::cell::Cell::new(None),
    });
    let Some(registration) = InspectorContext::register(state.clone()) else {
        return false;
    };
    let ui = Inspector {
        owner: app().main.get(),
        context: registration.token(),
        on_edit: Some(model_edit),
        ..Default::default()
    };
    // SAFETY: the inspector receives a token and edits detached options.
    let accepted = unsafe { fields.edit_using(wide_str!("Export 3D Model"), &mut options, ui) };
    std::mem::drop(registration);
    if !accepted || !source.current() || !matches!(state.measured.get(), Some((_, Some(_)))) {
        return true;
    }
    OPTIONS.set(options.view().duplicate());
    unsafe { choose_model_path(options, converter, source) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_choices_keep_the_same_model_until_geometry_options_change() {
        let mut options = model_defaults(MODEL_EXPORT).unwrap();
        assert!(options.view().is(c"format", c"glb"));
        assert_eq!(geometry_mask(options.view()), 15);
        for format in MODEL_FORMATS {
            options.edit().set_text(c"format", format.name);
            assert_eq!(
                model_format(options.view()).unwrap().command,
                format.command
            );
            assert_eq!(geometry_mask(options.view()), 15);
        }
        options.edit().set_flag(c"currentFloorOnly", true);
        assert_eq!(geometry_mask(options.view()), 31);
        options.edit().set_flag(c"roof", false);
        assert_eq!(geometry_mask(options.view()), 27);
        assert!(model_defaults(-7).is_none());
    }

    #[test]
    fn materials_prompt_keeps_the_base_filename_and_the_original_length_limit() {
        let path =
            DrawingPath::new(&r"C:\Models\My plan.OBJ".encode_utf16().collect::<Vec<_>>()).unwrap();
        let material = companion_path(&path).unwrap();
        let question = replacement_prompt(&material);
        assert_eq!(
            String::from_utf16(wide_content(&question)).unwrap(),
            "Replace the existing material file My plan.mtl as well?"
        );
        let path = DrawingPath::new(&vec![u16::from(b'a'); 1200]).unwrap();
        let text = String::from_utf16(wide_content(&replacement_prompt(&path))).unwrap();
        assert!(text.contains(&"a".repeat(900)) && !text.contains(&"a".repeat(901)));
    }

    fn face(rgb: u32, seed: f32) -> StudioFace {
        StudioFace {
            rgb,
            xyz: [seed; 9],
        }
    }

    fn vertex(x: f32, y: f32, z: f32) -> Vertex {
        Vertex {
            xyz: [x, y, z],
            n: [0.0, 1.0, 0.0],
            uv: [0.25, 0.75],
        }
    }

    fn work() -> Work {
        Work::new().expect("work tables")
    }

    fn point(x: f64, y: f64, z: f64) -> V3 {
        V3 { x, y, z }
    }

    /// Feeds a triangle through the scene callback, as scene_build does.
    fn add_face(m: &mut Model, at: V3, rgb: u32, glass: bool) {
        let sink = ModelSink::new(m);
        let ctx = sink.token();
        let (b, c) = (
            plus(at, point(12.0, 0.0, 0.0)),
            plus(at, point(0.0, 0.0, 12.0)),
        );
        // SAFETY: ctx is the only pointer to the model during the call.
        unsafe {
            if glass {
                model_glass(ctx, at, b, c, rgb);
            } else {
                model_face(ctx, at, b, c, rgb);
            }
        }
        sink.finish();
    }

    /// A model that spools to a scratch file, or None when no temporary
    /// file can be made on this machine.
    fn spooled_model() -> Option<Model<'static>> {
        let mut m = Model::new(PlanRef::empty(), PlanEdit::missing(), OBJ_FILE);
        m.work = Some(work());
        m.store.open().then_some(m)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn studio_names_truncate_like_snprintf() {
        assert_eq!(&studio_name(0x00FF10), b"C00FF10\0");
        assert_eq!(&studio_name(0x1234_5678), b"C123456\0");
        assert_eq!(&fixed_name::<10>("M00000001"), b"M00000001\0");
        assert_eq!(&fixed_name::<10>("M123456789"), b"M12345678\0");
    }

    #[test]
    fn studio_block_sizes_match_its_chunk_headers() {
        let batch = [face(0x10, 1.0), face(0x10, 2.0), face(0x20, 3.0)];
        let mut defined = vec![0u8; 2097152];
        let (mut colors, mut objects) = (0u32, 0u32);
        let mut out = Vec::new();
        assert!(studio_block(
            &batch,
            &mut defined,
            &mut colors,
            &mut objects,
            &mut out
        ));
        assert_eq!((colors, objects), (2, 1));
        let n = 3u32;
        let verts = 8 + 36 * n;
        let faces = 8 + 8 * n + 16 * 2 + 2 * n + 6 + 4 * n;
        let mesh = 6 + verts + 54 + faces;
        assert_eq!(out.len() as u32, 2 * 85 + 16 + mesh);
        assert_eq!(out[..2], 45055u16.to_ne_bytes());
        assert_eq!(out[6 + 6..6 + 14], *b"C000010\0");
        let object = 2 * 85;
        assert_eq!(out[object..object + 2], 16384u16.to_ne_bytes());
        assert_eq!(out[object + 2..object + 6], (16 + mesh).to_ne_bytes());
        assert_eq!(out[object + 6..object + 16], *b"M00000001\0");

        // Known colours are not defined twice.
        let mut again = Vec::new();
        assert!(studio_block(
            &batch,
            &mut defined,
            &mut colors,
            &mut objects,
            &mut again
        ));
        assert_eq!((colors, objects), (2, 2));
        assert_eq!(again.len() as u32, 16 + mesh);
    }

    #[test]
    fn studio_block_rejects_what_it_cannot_index() {
        let mut defined = vec![0u8; 2097152];
        let (mut colors, mut objects) = (0u32, 0u32);
        let mut out = Vec::new();
        let wide_color = [face(0x0100_0000, 0.0)];
        assert!(!studio_block(
            &wide_color,
            &mut defined,
            &mut colors,
            &mut objects,
            &mut out
        ));
        assert!(out.is_empty());
        let mut full = 65535u32;
        let one = [face(7, 0.0)];
        assert!(!studio_block(
            &one,
            &mut defined,
            &mut full,
            &mut objects,
            &mut out
        ));
        let many = vec![face(1, 0.0); STUDIO_BATCH as usize + 1];
        assert!(!studio_block(
            &many,
            &mut defined,
            &mut colors,
            &mut objects,
            &mut out
        ));
    }

    #[test]
    fn vertex_streams_match_the_packed_memory_layout() {
        let v = [vertex(1.0, -2.5, 3.25), vertex(-0.0, f32::NAN, 9.0)];
        assert_eq!(std::mem::offset_of!(Vertex, xyz), 0);
        assert_eq!(std::mem::offset_of!(Vertex, n), 12);
        assert_eq!(std::mem::offset_of!(Vertex, uv), 24);
        let expected: Vec<_> = v
            .iter()
            .flat_map(|vertex| vertex.xyz.into_iter().chain(vertex.n).chain(vertex.uv))
            .flat_map(f32::to_ne_bytes)
            .collect();
        let raw = expected.as_slice();
        assert_eq!(size_of::<Vertex>(), 32);
        assert_eq!(vertex_stream(&v).collect::<Vec<u8>>(), raw);
        assert_eq!(
            crate::fnv64(HASH_BASIS, vertex_stream(&v)),
            crate::fnv64(HASH_BASIS, raw.iter().copied())
        );
        let index = [1u16, 0x1234, 65535];
        let bytes: Vec<u8> = index_stream(&index).collect();
        assert_eq!(bytes.len(), 6);
        assert_eq!(bytes[2..4], 0x1234u16.to_ne_bytes());
        let mut stream = MeshStore::default();
        assert!(stream.open());
        let pos = stream.append(raw).unwrap();
        assert_eq!(stream.matches(pos, raw), Some(true));
        assert_eq!(stream.matches(pos, &[1]), Some(false));
        assert_eq!(stream.matches(pos + 1, raw), None);
    }

    #[test]
    fn welding_reuses_bitwise_equal_vertices() {
        let mut w = work();
        let mut g = Geometry::default();
        assert_eq!(weld_vertex(&mut w, &mut g, vertex(1.0, 2.0, 3.0)), 0);
        assert_eq!(weld_vertex(&mut w, &mut g, vertex(-4.0, 0.0, 8.0)), 1);
        assert_eq!(weld_vertex(&mut w, &mut g, vertex(1.0, 2.0, 3.0)), 0);
        // Signed zeros differ in memory, so they stay separate vertices.
        assert_eq!(weld_vertex(&mut w, &mut g, vertex(-4.0, -0.0, 8.0)), 2);
        assert_eq!(g.n, 3);
        assert_eq!(g.lo, [-4.0, 0.0, 3.0]);
        assert_eq!(g.hi, [1.0, 2.0, 8.0]);
        for k in 0..g.n as usize {
            assert_eq!(w.slots[w.used[k] as usize] as usize, k + 1);
        }
    }

    #[test]
    fn layer_names_are_classified() {
        assert!(site_layer_name(b"terrain"));
        assert!(site_layer_name(b"landscaping-beds"));
        assert!(!site_layer_name(b"sit"));
        assert!(!site_layer_name(b"roof-site"));
        assert!(furniture_layer_name(b"hvac"));
        assert!(!furniture_layer_name(b"hvac2"));
        assert!(!furniture_layer_name(b""));
    }

    #[test]
    fn tokens_stop_at_the_terminator() {
        let mut name: [i8; 12] = [0; 12];
        for (slot, byte) in name.iter_mut().zip(*b"A b/1-2.x\xE9\0?!") {
            *slot = byte as i8;
        }
        safe_token(&mut name);
        let bytes: Vec<u8> = name.iter().map(|c| *c as u8).collect();
        assert_eq!(bytes, b"A_b_1-2.x_\0?");
        let mut full: [i8; 3] = [32; 3];
        safe_token(&mut full);
        assert_eq!(full, [95; 3]);
    }

    #[test]
    fn checksums_match_the_zip_reference_value() {
        let table = crc_table();
        assert_eq!(!crc_update(&table, !0, b"123456789"), 0xCBF4_3926);
        let split = crc_update(&table, crc_update(&table, !0, b"1234"), b"56789");
        assert_eq!(!split, 0xCBF4_3926);
    }

    #[test]
    fn zip_headers_pad_data_to_64_bytes() {
        let mut e = Entry {
            crc: 0x1122_3344,
            size: 5,
            offset: 100,
            ..Default::default()
        };
        assert!(entry_name(&mut e, b"model/house.obj"));
        let local = zip_header_bytes(&e, false);
        assert_eq!(local[..4], 67324752u32.to_ne_bytes());
        assert_eq!(local[14..18], 0x1122_3344u32.to_ne_bytes());
        assert_eq!(local[26..28], 15u16.to_ne_bytes());
        assert_eq!(&local[30..45], b"model/house.obj");
        assert_eq!((e.offset as usize + local.len()) % 64, 0);
        assert_eq!(local[45..47], 6534u16.to_ne_bytes());
        let central = zip_header_bytes(&e, true);
        assert_eq!(central.len(), 46 + 15);
        assert_eq!(central[..4], 33639248u32.to_ne_bytes());
        assert_eq!(central[42..46], 100u32.to_ne_bytes());
        assert!(!entry_name(&mut e, &[b'a'; 260]));
        assert!(entry_name(&mut e, &[b'a'; 259]));
        assert_eq!(zip_header_bytes(&e, true).len(), 46 + 259);
    }

    #[test]
    fn material_paths_follow_the_obj_path() {
        assert_eq!(filename_start(&wide("C:\\a/b\\house.obj")), 7);
        assert_eq!(filename_start(&wide("house.obj")), 0);
        assert_eq!(
            companion_units(&wide("C:\\out.dir\\House.OBJ")),
            Some(wide("C:\\out.dir\\House.mtl\0"))
        );
        assert_eq!(companion_units(&wide("C:\\out.obj\\house")), None);
        assert_eq!(companion_units(&wide("house.objx")), None);
        assert_eq!(companion_units(&wide("house.ob")), None);
        let mut long = vec![97u16; 32727];
        long.extend(wide(".obj"));
        assert_eq!(long.len(), 32731);
        assert_eq!(companion_units(&long), None);
        long.remove(0);
        assert_eq!(companion_units(&long).map(|name| name.len()), Some(32731));
    }

    #[test]
    fn bounds_and_world_points_use_plain_references() {
        let mut b = ModelBounds {
            lo: V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            hi: V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            triangles: 0,
        };
        extend_model(
            &mut b,
            V3 {
                x: -1.0,
                y: 2.0,
                z: 0.5,
            },
        );
        assert_eq!((b.lo.x, b.hi.y, b.hi.z), (-1.0, 2.0, 0.5));
        let part = Piece {
            origin: V3 {
                x: 10.0,
                y: 20.0,
                z: 30.0,
            },
            ..Default::default()
        };
        let p = world_point(&part, &vertex(1.0, 2.0, 3.0));
        assert_eq!((p.x, p.y, p.z), (11.0, 22.0, 33.0));
    }

    #[test]
    fn work_tables_have_their_fixed_sizes() {
        let w = work();
        assert!(w.faces.is_empty() && w.faces.capacity() >= MESH_BATCH as usize);
        assert!(w.material.is_empty() && w.material.capacity() >= MAX_FINISHES as usize);
        assert_eq!(w.v.len(), 3 * MESH_BATCH as usize);
        assert_eq!(w.index.len(), w.v.len());
        assert_eq!(w.used.len(), w.v.len());
        assert_eq!(w.slots.len(), VERTEX_SLOTS as usize);
        assert_eq!(w.by_hash.len(), MAX_PARTS as usize);
        assert_eq!(w.paint.len(), 2 * MAX_FINISHES as usize);
        // Every welded vertex index must fit the 16 bit index buffer.
        assert!(w.v.len() <= 65536);
        assert_eq!(filled(7u8, 3), Some(vec![7u8; 3]));
        let studio = Studio::new().expect("studio tables");
        assert_eq!(studio.defined.len(), STUDIO_COLOR_BYTES);
        assert!(studio.batch.capacity() >= STUDIO_BATCH as usize);
    }

    #[test]
    fn name_fields_compare_up_to_the_terminator() {
        let mut a: [i8; 8] = [65, 66, 0, 9, 9, 9, 9, 9];
        let b: [i8; 8] = [65, 66, 0, 0, 0, 0, 0, 0];
        assert_eq!(c_text(&a), c_text(&b));
        assert_eq!(c_text(&a).len(), 2);
        a[2] = 67;
        assert_ne!(c_text(&a), c_text(&b));
        assert_eq!(c_text(&[1i8; 4]).len(), 4);
    }

    #[test]
    fn overlapping_scene_callbacks_fail_without_borrowing_the_model_twice() {
        let mut model = Model::new(PlanRef::empty(), PlanEdit::missing(), 0);
        model.measuring = true;
        let sink = ModelSink::new(&mut model);
        sink.update(|_, _| sink.update(|_, _| panic!("overlapping scene borrows")));
        sink.finish();
        assert!(model.fail);
        assert_eq!(model.bounds.triangles, 0);
    }

    #[test]
    fn private_export_layers_never_change_the_active_plan() {
        let mut drawing = json::Owned::from_bytes(
            br#"{"layers3d":{"roof":false},"userLayers":[{"visible3d":false}]}"#,
        )
        .unwrap();
        let before = drawing.view().stamp(0);
        let mut opts = model_defaults(STL_FILE).unwrap();
        opts.edit().set_flag(c"visibleOnly", false);
        with_model(drawing.edit(), opts.view(), STL_FILE, |m| {
            let view = m.drawing.view();
            assert!(view.field(c"userLayers").at(0).flag(c"visible3d"));
            assert!(!view.field(c"layers3d").has(c"roof"));
            assert!(view.field(c"layers3d").flag(c"plumbing"));
            m.drawing.set_text(c"extra", c"only the copy");
        })
        .unwrap();
        assert_eq!(drawing.view().stamp(0), before);
    }

    #[test]
    fn measuring_counts_triangles_without_work_tables() {
        let mut m = Model::new(PlanRef::empty(), PlanEdit::missing(), 0);
        m.measuring = true;
        add_face(&mut m, point(0.0, 0.0, 0.0), 0x00FF00, false);
        add_face(&mut m, point(100.0, 50.0, -20.0), 0x00FF00, true);
        // Degenerate triangles are skipped without failing the model.
        let sink = ModelSink::new(&mut m);
        let ctx = sink.token();
        let p = point(1.0, 1.0, 1.0);
        // SAFETY: ctx is the only pointer to the model during the call.
        unsafe { model_face(ctx, p, p, p, 0) };
        sink.finish();
        assert!(!m.fail);
        assert_eq!(m.bounds.triangles, 2);
        assert_eq!(
            (m.bounds.lo.x, m.bounds.lo.y, m.bounds.lo.z),
            (0.0, 0.0, -20.0)
        );
        assert_eq!(
            (m.bounds.hi.x, m.bounds.hi.y, m.bounds.hi.z),
            (112.0, 50.0, 12.0)
        );
        assert!(m.finishes.is_empty() && m.pieces.is_empty() && m.work.is_none());
        // Coordinates far outside any house fail the model.
        add_face(&mut m, point(1e14, 0.0, 0.0), 0, false);
        assert!(m.fail);
    }

    #[test]
    fn faces_without_work_tables_fail_instead_of_crashing() {
        let mut m = Model::new(PlanRef::empty(), PlanEdit::missing(), OBJ_FILE);
        add_face(&mut m, point(0.0, 0.0, 0.0), 0x123456, false);
        assert!(m.fail);
        assert!(m.finishes.is_empty());
    }

    #[test]
    fn finishes_are_found_again_by_colour_and_glass() {
        let mut m = Model::new(PlanRef::empty(), PlanEdit::missing(), OBJ_FILE);
        m.work = Some(work());
        let mut book = SceneBook::default();
        // SAFETY: plain colours never reach the material book or the spool.
        unsafe {
            assert_eq!(finish_index(&mut m, &mut book, 0x102030, -1, false), 0);
            assert_eq!(finish_index(&mut m, &mut book, 0x102030, -1, true), 1);
            assert_eq!(finish_index(&mut m, &mut book, 0x405060, -1, false), 2);
            assert_eq!(finish_index(&mut m, &mut book, 0x102030, -1, false), 0);
            assert_eq!(finish_index(&mut m, &mut book, 0x102030, -1, true), 1);
        }
        assert_eq!(m.finishes.len(), 3);
        assert_eq!(m.finishes[1].opacity, 0.28);
        assert_eq!((m.finishes[2].first, m.finishes[2].last), (-1, -1));
        assert_eq!(m.finishes[0].image, -1);
    }

    #[test]
    fn geometry_reads_check_offsets_counts_indices_and_short_files() {
        let mut store = MeshStore::default();
        assert!(store.open());
        let mut work = work();
        let mut geometry = Geometry {
            n: 1,
            indices: 3,
            ..Geometry::default()
        };
        let mut data = vec![0u8; VERTEX_BYTES + 3 * INDEX_BYTES];
        data[VERTEX_BYTES..VERTEX_BYTES + INDEX_BYTES].copy_from_slice(&1u16.to_ne_bytes());
        assert_eq!(store.append(&data), Some(0));
        assert!(!read_geometry(&mut store, &geometry, &mut work));
        data.fill(0);
        geometry.start = store.append(&data).unwrap();
        assert!(read_geometry(&mut store, &geometry, &mut work));
        for bad in [
            Geometry {
                start: -1,
                ..geometry
            },
            Geometry { n: -1, ..geometry },
            Geometry {
                indices: 2,
                ..geometry
            },
            Geometry {
                indices: 6,
                ..geometry
            },
            Geometry {
                start: i32::MAX,
                ..geometry
            },
        ] {
            assert!(!read_geometry(&mut store, &bad, &mut work));
        }
        store
            .file
            .as_ref()
            .unwrap()
            .set_len(store.size - 1)
            .unwrap();
        assert!(!read_geometry(&mut store, &geometry, &mut work));
        store.size = MAX_MODEL_BYTES as u64;
        assert_eq!(store.append(&[1]), None);
    }

    #[test]
    fn archive_refuses_a_short_read_and_checks_space_for_the_header() {
        let mut stream = ModelStream::new().unwrap();
        // SAFETY: the test owns this writable stream until the closure ends.
        unsafe {
            NativeOutput::with(stream.raw(), |out| {
                let mut zip = Archive::new(out, 0).unwrap();
                assert!(zip
                    .add(b"huge", &b""[..], MAX_MODEL_BYTES as usize)
                    .is_none());
                assert_eq!(out.position(), Some(0));
                assert!(zip.add(b"texture", &b"abc"[..], 4).is_none());
                assert!(zip.entries.is_empty());
            })
        }
        .unwrap();
    }

    #[test]
    fn equal_shapes_share_one_stored_geometry() {
        let Some(mut m) = spooled_model() else {
            return;
        };
        let first = point(10.0, 0.0, 5.0);
        add_face(&mut m, first, 0x808080, false);
        add_face(&mut m, plus(first, point(12.0, 0.0, 0.0)), 0x808080, false);
        add_face(&mut m, first, 0x808080, true);
        flush_parts(&mut m);
        assert!(!m.fail);
        assert_eq!(
            (m.pieces.len(), m.geometry.len(), m.finishes.len()),
            (2, 2, 2)
        );
        // The same two triangles somewhere else reuse the first geometry.
        for (slot, byte) in m.group.iter_mut().zip(*b"Roof") {
            *slot = byte as i8;
        }
        let second = point(-300.0, 96.0, 40.0);
        add_face(&mut m, second, 0x808080, false);
        add_face(&mut m, plus(second, point(12.0, 0.0, 0.0)), 0x808080, false);
        flush_parts(&mut m);
        assert!(!m.fail);
        assert_eq!((m.pieces.len(), m.geometry.len()), (3, 2));
        assert_eq!(m.pieces[2].geometry, m.pieces[0].geometry);
        assert_eq!(c_text(&m.pieces[0].group), &[] as &[i8]);
        assert_eq!(c_text(&m.pieces[2].group).len(), 4);
        assert_eq!((m.pieces[0].material, m.pieces[1].material), (0, 1));
        let work = m.work.as_mut().expect("work tables");
        assert!(work.faces.is_empty() && work.material.is_empty());
        assert!(work.slots.iter().all(|slot| *slot == 0));
        // Two triangles sharing one corner weld to five vertices.
        let g = m.geometry[0];
        assert_eq!((g.n, g.indices), (5, 6));
        work.v[..5].fill(Vertex::default());
        work.index[..6].fill(9);
        assert!(read_geometry(&mut m.store, &g, work));
        assert_eq!(work.index[..6], [0u16, 1, 2, 1, 3, 4]);
        assert_eq!(work.v[0].xyz, [0.0, 0.0, 0.0]);
        let corner = world_point(&m.pieces[2], &work.v[4]);
        assert_eq!((corner.x, corner.y, corner.z), (-288.0, 96.0, 52.0));
        // A geometry that cannot fit the tables is refused, not read.
        let bad = Geometry { n: 1 << 20, ..g };
        assert!(!read_geometry(&mut m.store, &bad, work));
        assert_eq!(m.bounds.triangles, 5);
    }
}
