use crate::*;
const STUDIO_BATCH: i32 = 21845;
#[repr(C)]
#[derive(Copy, Clone)]
struct StudioFace {
    pub rgb: u32,
    pub xyz: [f32; 9],
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Studio {
    pub batch: [StudioFace; 21845],
    pub defined: [u8; 2097152],
    pub n: u32,
    pub objects: u32,
    pub colors: u32,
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

unsafe fn studio_flush(s: *mut Studio, f: *mut c_void) -> bool {
    if (*s).n == 0 {
        return true;
    }
    // SAFETY: flat_model owns the calloc'd Studio block and holds no other
    // reference to it while a batch is flushed.
    let studio: &mut Studio = unsafe { &mut *s };
    let Some(batch) = studio.batch.get_mut(..studio.n as usize) else {
        return false;
    };
    // Preserve the Windows sort order for faces of the same colour.
    crt_sort(batch, |a, b| a.rgb.cmp(&b.rgb));
    let mut out: Vec<u8> = Vec::new();
    let ok: bool = studio_block(
        batch,
        &mut studio.defined,
        &mut studio.colors,
        &mut studio.objects,
        &mut out,
    );
    write_bytes(f, &out);
    if !ok {
        return false;
    }
    studio.n = 0u32;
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
#[repr(C)]
#[derive(Copy, Clone)]
struct ModelFormat {
    pub command: i32,
    pub name: *mut i8,
    pub extension: *mut u16,
    pub filter: *mut u16,
}
static mut formats: [ModelFormat; 8] = [
    ModelFormat {
        command: GLB_FILE,
        name: c"glb".as_ptr().cast_mut(),
        extension: wide_ptr!(".glb"),
        filter: wide_ptr!("Binary glTF (*.glb)\0*.glb\0"),
    },
    ModelFormat {
        command: GLTF_FILE,
        name: c"gltf".as_ptr().cast_mut(),
        extension: wide_ptr!(".gltf"),
        filter: wide_ptr!("glTF (*.gltf)\0*.gltf\0"),
    },
    ModelFormat {
        command: DAE_FILE,
        name: c"dae".as_ptr().cast_mut(),
        extension: wide_ptr!(".dae"),
        filter: wide_ptr!("COLLADA (*.dae)\0*.dae\0"),
    },
    ModelFormat {
        command: OBJ_FILE,
        name: c"obj".as_ptr().cast_mut(),
        extension: wide_ptr!(".obj"),
        filter: wide_ptr!("Wavefront OBJ (*.obj)\0*.obj\0"),
    },
    ModelFormat {
        command: STUDIO_FILE,
        name: c"3ds".as_ptr().cast_mut(),
        extension: wide_ptr!(".3ds"),
        filter: wide_ptr!("3D Studio (*.3ds)\0*.3ds\0"),
    },
    ModelFormat {
        command: DXF3D_FILE,
        name: c"dxf".as_ptr().cast_mut(),
        extension: wide_ptr!(".dxf"),
        filter: wide_ptr!("3D DXF (*.dxf)\0*.dxf\0"),
    },
    ModelFormat {
        command: STL_FILE,
        name: c"stl".as_ptr().cast_mut(),
        extension: wide_ptr!(".stl"),
        filter: wide_ptr!("Binary STL (*.stl)\0*.stl\0"),
    },
    ModelFormat {
        command: USDZ_FILE,
        name: c"usdz".as_ptr().cast_mut(),
        extension: wide_ptr!(".usdz"),
        filter: wide_ptr!("USDZ (*.usdz)\0*.usdz\0"),
    },
];
unsafe fn model_format(options: *mut Json) -> *mut ModelFormat {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[ModelFormat; 8]>() / size_of::<ModelFormat>()) as i32)) {
            if is(
                options,
                c"format".as_ptr().cast_mut(),
                formats[i as usize].name,
            ) {
                return (&raw mut formats as *mut ModelFormat).offset(i as isize);
            }
            i += 1;
        }
    }
    return null_mut::<ModelFormat>();
}

#[no_mangle]
pub unsafe extern "C" fn model_options(mut command: i32) -> *mut Json {
    if command == MODEL_EXPORT {
        command = GLB_FILE;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[ModelFormat; 8]>() / size_of::<ModelFormat>()) as i32)) {
            {
                if command != formats[i as usize].command {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let o: *mut Json = node(OBJECT);
                setstr(o, c"format".as_ptr().cast_mut(), formats[i as usize].name);
                setstr(o, c"units".as_ptr().cast_mut(), c"m".as_ptr().cast_mut());
                setstr(o, c"scale".as_ptr().cast_mut(), c"100".as_ptr().cast_mut());
                setstr(
                    o,
                    c"dwgVersion".as_ptr().cast_mut(),
                    c"ACAD2018".as_ptr().cast_mut(),
                );
                setstr(
                    o,
                    c"version".as_ptr().cast_mut(),
                    c"AC1018".as_ptr().cast_mut(),
                );
                setbool(o, c"aci".as_ptr().cast_mut(), false);
                setbool(o, c"model".as_ptr().cast_mut(), true);
                setbool(o, c"zip".as_ptr().cast_mut(), true);
                setbool(o, c"terrain".as_ptr().cast_mut(), true);
                setbool(o, c"furniture".as_ptr().cast_mut(), true);
                setbool(o, c"roof".as_ptr().cast_mut(), true);
                setbool(o, c"visibleOnly".as_ptr().cast_mut(), true);
                return o;
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

fn archive_model(o: PlanRef<'_>) -> bool {
    return ((o.is(c"format", c"obj") as i32) != 0 || (o.is(c"format", c"dae") as i32) != 0)
        && (o.flag(c"zip") as i32) != 0;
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
#[derive(Copy, Clone)]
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
#[repr(C)]
#[derive(Copy, Clone)]
struct Work {
    pub faces: [ModelFace; 16384],
    pub v: [Vertex; 49152],
    pub index: [u16; 49152],
    pub slots: [u16; 131072],
    pub used: [i32; 49152],
    pub material: [i32; 8192],
    pub by_hash: [i32; 65536],
    pub paint: [i32; 16384],
    pub n: i32,
    pub colors: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Model {
    pub options: *mut Json,
    pub p: *mut Json,
    pub book: MaterialBook,
    pub bounds: ModelBounds,
    pub fail: bool,
    pub measuring: bool,
    pub skip: bool,
    pub textures: bool,
    pub terrain: bool,
    pub furniture: bool,
    pub roof: bool,
    pub cmd: i32,
    pub group: [i8; 192],
    pub source: *mut Json,
    pub work: *mut Work,
    pub pieces: *mut Piece,
    pub geometry: *mut Geometry,
    pub finishes: *mut Finish,
    pub count: i32,
    pub unique: i32,
    pub materials: i32,
    pub images: i32,
    pub store: *mut c_void,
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

unsafe fn read_geometry(m: *mut Model, index: i32) -> bool {
    let g: Geometry = *(*m).geometry.offset(index as isize);
    // SAFETY: the work block lives as long as the model and callers only
    // keep raw pointers to it across this call.
    let w: &mut Work = unsafe { &mut *(*m).work };
    let (Some(v), Some(indices)) = (
        w.v.get_mut(..g.n as usize),
        w.index.get_mut(..g.indices as usize),
    ) else {
        return false;
    };
    return (fseek((*m).store, g.start, 0) == 0
        && fread(
            v.as_mut_ptr() as *mut c_void,
            size_of::<Vertex>(),
            v.len(),
            (*m).store,
        ) == v.len()
        && fread(
            indices.as_mut_ptr() as *mut c_void,
            size_of::<u16>(),
            indices.len(),
            (*m).store,
        ) == indices.len());
}

/// True when every byte of `block` equals the next bytes of `data`.
fn same_bytes(block: &[u8], data: &mut impl Iterator<Item = u8>) -> bool {
    block.iter().all(|byte| data.next() == Some(*byte))
}

unsafe fn matches(f: *mut c_void, mut data: impl Iterator<Item = u8>, mut size: usize) -> bool {
    let mut buf: [u8; 8192] = [0; 8192];
    while size != 0 {
        let n: usize = size.min(buf.len());
        let block: &mut [u8] = &mut buf[..n];
        if fread(block.as_mut_ptr() as *mut c_void, 1usize, n, f) != n
            || !same_bytes(block, &mut data)
        {
            return false;
        }
        size -= n;
    }
    return true;
}

unsafe fn store_geometry(m: *mut Model, g: *mut Geometry) -> i32 {
    // SAFETY: flush_parts passes its own local geometry and the model's work
    // block; neither is referenced elsewhere during this call.
    let work: &mut Work = unsafe { &mut *(*m).work };
    let g: &mut Geometry = unsafe { &mut *g };
    let (Some(v), Some(index)) = (
        work.v.get(..g.n as usize),
        work.index.get(..g.indices as usize),
    ) else {
        return -1i32;
    };
    let vertices: usize = std::mem::size_of_val(v);
    let indices: usize = std::mem::size_of_val(index);
    let h: u64 = crate::fnv64(HASH_BASIS, vertex_stream(v));
    g.key = crate::fnv64(h, index_stream(index));
    let slot: usize = (g.key & ((MAX_PARTS - 1) as u64)) as usize;
    let f: *mut c_void = (*m).store;
    {
        let mut i: i32 = work.by_hash[slot] - 1;
        while i >= 0 {
            let candidate: Geometry = *(*m).geometry.offset(i as isize);
            if candidate.key == g.key && candidate.n == g.n && candidate.indices == g.indices {
                if fseek(f, candidate.start, 0) != 0 {
                    return -1i32;
                }
                let equal: bool = matches(f, vertex_stream(v), vertices)
                    && matches(f, index_stream(index), indices);
                if ferror(f) != 0 || fseek(f, 0, 2) != 0 {
                    return -1i32;
                }
                if equal {
                    return i;
                }
            }
            i = candidate.next;
        }
    }
    if ((*m).unique % 256) == 0 {
        (*m).geometry = (resize(
            (*m).geometry as *mut c_void,
            (size_of::<Geometry>() * (((*m).unique as usize) + 256usize)),
        ) as *mut Geometry);
    }
    g.start = ftell(f);
    if (g.start < 0
        || (g.start as usize) + vertices + indices > (MAX_MODEL_BYTES as usize)
        || fwrite(v.as_ptr() as *mut c_void, 1usize, vertices, f) != vertices
        || fwrite(index.as_ptr() as *mut c_void, 1usize, indices, f) != indices)
    {
        return -1i32;
    }
    g.next = work.by_hash[slot] - 1;
    (*(*m).geometry.offset((*m).unique as isize)) = *g;
    work.by_hash[slot] = (*m).unique + 1;
    return {
        let old = (*m).unique;
        (*m).unique += 1;
        old
    };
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

unsafe fn flush_parts(m: *mut Model) {
    let w: *mut Work = (*m).work;
    if ((*m).fail as i32) != 0 || w.is_null() || (*w).n == 0 {
        return;
    }
    {
        let mut j: i32 = 0;
        while j < (*w).colors {
            {
                let color0: i32 = (*w).material[j as usize];
                let mat: *mut Finish = (*m).finishes.offset(color0 as isize);
                if (*m).count >= MAX_PARTS || (*mat).first < 0 || (*mat).first >= (*w).n {
                    (*m).fail = true;
                    return;
                }
                let mut g: Geometry = Geometry::default();
                let start: V3 = (*w).faces[(*mat).first as usize].p[0];
                {
                    let mut i: i32 = (*mat).first;
                    while i >= 0 {
                        {
                            let t: *mut ModelFace =
                                (&raw mut (*w).faces as *mut ModelFace).offset(i as isize);
                            {
                                let mut c: i32 = 0;
                                while c < 3 {
                                    {
                                        let pos: V3 =
                                            plus((*t).p[c as usize], times(start, -1i32 as f64));
                                        let v0: Vertex = Vertex {
                                            xyz: [pos.x as f32, pos.y as f32, pos.z as f32],
                                            n: [(*t).n.x as f32, (*t).n.y as f32, (*t).n.z as f32],
                                            uv: [
                                                (*t).uv[c as usize].x as f32,
                                                (*t).uv[c as usize].y as f32,
                                            ],
                                        };
                                        (*w).index[{
                                            let old = g.indices;
                                            g.indices += 1;
                                            old
                                        }
                                            as usize] = weld_vertex(&mut *w, &mut g, v0) as u16;
                                    }
                                    c += 1;
                                }
                            }
                        }
                        i = (*w).faces[i as usize].next;
                    }
                }
                (*mat).first = {
                    let value = -1i32;
                    (*mat).last = value;
                    value
                };
                {
                    let mut k: i32 = 0;
                    while k < g.n {
                        (*w).slots[(*w).used[k as usize] as usize] = 0u16;
                        k += 1;
                    }
                }
                let gi: i32 = store_geometry(m, &raw mut g);
                if gi < 0 {
                    (*m).fail = true;
                    return;
                }
                if ((*m).count % 256) == 0 {
                    (*m).pieces = (resize(
                        (*m).pieces as *mut c_void,
                        ((((*m).count as usize) + 256usize) * size_of::<Piece>()),
                    ) as *mut Piece);
                }
                let piece: *mut Piece = (*m).pieces.offset({
                    let old = (*m).count;
                    (*m).count += 1;
                    old
                } as isize);
                (*piece) = Piece {
                    origin: start,
                    material: color0,
                    geometry: gi,
                    ..Default::default()
                };
                strcpy(
                    &raw mut (*piece).group as *mut i8,
                    &raw mut (*m).group as *mut i8,
                );
            }
            j += 1;
        }
    }
    (*w).colors = {
        let value = 0;
        (*w).n = value;
        value
    };
}

/* The live renderer caches images for repeated drawing. An export needs
each image only once. Store the encoded PNG alongside the geometry and
release its pixels before preparing the next material. */

unsafe fn stage_texture(m: *mut Model, mat: *mut Finish) -> bool {
    let f: *mut c_void = (*m).store;
    let t: *mut MaterialMap = (*m).book.maps.offset((*mat).map as isize);
    let options: *mut Json = node(OBJECT);
    setbool(options, c"alpha".as_ptr().cast_mut(), (*mat).alpha);
    (*mat).start = ftell(f);
    let ok: bool = encode_pixels(f, (*t).pixels as *mut u8, (*t).width, (*t).height, options);
    drop(options);
    (*mat).size = ftell(f) - (*mat).start;
    free((*t).pixels as *mut c_void);
    free((*t).relief as *mut c_void);
    (*t).pixels = null_mut::<u32>();
    (*t).relief = null_mut::<u8>();
    (*t).prepared = false;
    (*m).book.bytes = 0usize;
    return (ok as i32) != 0 && (model_size_ok(f) as i32) != 0 && (*mat).size > 0;
}

unsafe fn finish_index(m: *mut Model, rgb: u32, map: i32, glass: bool) -> i32 {
    let w: *mut Work = (*m).work;
    let mut h: i32 = ((((rgb.wrapping_mul(2654435761))
        ^ ((map.wrapping_add(1) as u32).wrapping_mul(65537)))
        ^ (if (glass as i32) != 0 { 2161u32 } else { 0u32 }))
        & ((MAX_FINISHES * 2 - 1) as u32)) as i32;
    while (*w).paint[h as usize] != 0 {
        let i: i32 = (*w).paint[h as usize] - 1;
        let f: *mut Finish = (*m).finishes.offset(i as isize);
        if ((*f).map == map
            && (*f).rgb == rgb
            && (map >= 0 || (((*f).opacity < 1.0f64) as i32) == (glass as i32)))
        {
            return i;
        }
        h = (h + 1) & (MAX_FINISHES * 2 - 1);
    }
    if (*m).materials >= MAX_FINISHES {
        return -1i32;
    }
    if ((*m).materials % 128) == 0 {
        (*m).finishes = (resize(
            (*m).finishes as *mut c_void,
            ((((*m).materials as usize) + 128usize) * size_of::<Finish>()),
        ) as *mut Finish);
    }
    let f: *mut Finish = (*m).finishes.offset((*m).materials as isize);
    (*f) = Finish {
        rgb: rgb,
        map: map,
        image: -1i32,
        opacity: if (glass as i32) != 0 { 0.28f64 } else { 1.0f64 },
        rough: 0.85f64,
        first: -1i32,
        last: -1i32,
        ..Default::default()
    };
    if map >= 0 {
        let t: *mut MaterialMap = (*m).book.maps.offset(map as isize);
        (*f).opacity = (*t).opacity;
        if (*t).transmission > 0.01f64 && (*f).opacity > 0.9f64 {
            (*f).opacity *= 1.0f64 - 0.75f64 * (*t).transmission;
        }
        (*f).rough = (*t).rough;
        (*f).metal = (*t).metal;
        (*f).glow = (*t).light;
        (*f).strength = (*t).glow;
        if ((*m).textures as i32) != 0
            && (prepare_map(
                &raw mut (*m).book,
                map,
                (*m).p,
                if strncmp(
                    text((*t).def, c"texture".as_ptr().cast_mut()),
                    c"asset:".as_ptr().cast_mut(),
                    6usize,
                ) == 0
                {
                    1024
                } else {
                    512
                },
                false,
            ) as i32)
                != 0
        {
            (*f).image = {
                let old = (*m).images;
                (*m).images += 1;
                old
            };
            {
                let mut i: i32 = 0;
                'cycle2: while i < (*t).width * (*t).height {
                    if ((*(*t).pixels.offset(i as isize)) >> 24) != 255u32 {
                        (*f).alpha = true;
                        break 'cycle2;
                    }
                    i += 1;
                }
            }
            if !stage_texture(m, f) {
                return -1i32;
            }
        }
    }
    (*w).paint[h as usize] = (*m).materials + 1;
    return {
        let old = (*m).materials;
        (*m).materials += 1;
        old
    };
}

unsafe extern "C" fn model_face(ctx: *mut c_void, a: V3, b: V3, c: V3, mut rgb: u32) {
    let m: *mut Model = ctx as *mut Model;
    if ((*m).fail as i32) != 0 || ((*m).skip as i32) != 0 {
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
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, n2 as f64) <= 0)
        || !(dot3(a, a) + dot3(b, b) + dot3(c, c) < 1e+26f64)
        || (*m).bounds.triangles >= MAX_TRIANGLES)
    {
        (*m).fail = true;
        return;
    }
    if (*m).bounds.triangles == 0 {
        (*m).bounds.lo = {
            let value = a;
            (*m).bounds.hi = value;
            value
        };
    }
    (*m).bounds.triangles += 1;
    extend_model(&mut (*m).bounds, a);
    extend_model(&mut (*m).bounds, b);
    extend_model(&mut (*m).bounds, c);
    if (*m).measuring {
        return;
    }
    let mut glass: bool = (rgb & 2147483648u32) != 0u32;
    let mut map: i32 = -1i32;
    let mut card: bool = false;
    if ((rgb & 1073741824u32) != 0 && ((rgb & 16777215u32) as i32) < (*m).book.count) {
        let ref_: *mut FinishRef = (*m).book.refs.offset(((rgb & 16777215u32) as i32) as isize);
        map = (*ref_).map;
        rgb = (*ref_).rgb;
        if map >= 0 {
            glass = false;
        }
        let props: *mut Json = get((*ref_).owner, c"props".as_ptr().cast_mut());
        card = (is(
            props,
            c"render".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && strncmp(
                text((*ref_).owner, c"catalogId".as_ptr().cast_mut()),
                c"plant-".as_ptr().cast_mut(),
                6usize,
            ) == 0;
    }
    let index: i32 = finish_index(m, rgb & 16777215u32, map, glass);
    if index < 0 {
        (*m).fail = true;
        return;
    }
    let f: *mut Finish = (*m).finishes.offset(index as isize);
    let w: *mut Work = (*m).work;
    if (*f).first < 0 {
        (*w).material[{
            let old = (*w).colors;
            (*w).colors += 1;
            old
        } as usize] = index;
        (*f).first = (*w).n;
    } else {
        (*w).faces[(*f).last as usize].next = (*w).n;
    }
    (*f).last = (*w).n;
    let t: *mut ModelFace = (&raw mut (*w).faces as *mut ModelFace).offset({
        let old = (*w).n;
        (*w).n += 1;
        old
    } as isize);
    (*t) = ModelFace {
        p: [a, b, c],
        n: times(n, 1.0f64 / sqrt(n2)),
        next: -1i32,
        ..Default::default()
    };
    if (*f).image >= 0 {
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    (*t).uv[i as usize] = if (card as i32) != 0 {
                        card_uv((*t).p[i as usize], (*t).n, a, b, c)
                    } else {
                        texture_uv(
                            (*m).book.maps.offset(map as isize),
                            (*t).p[i as usize],
                            (*t).n,
                        )
                    };
                    if !(fpclassify(
                        2,
                        1,
                        -1i32,
                        -2i32,
                        0,
                        ((*t).uv[i as usize].x + (*t).uv[i as usize].y) as f64,
                    ) <= 0)
                    {
                        (*m).fail = true;
                    }
                }
                i += 1;
            }
        }
    }
    if (*w).n == MESH_BATCH {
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

unsafe fn site_layer(layer: *mut i8) -> bool {
    // SAFETY: layer names reach this module as NUL terminated C strings.
    site_layer_name(unsafe { std::ffi::CStr::from_ptr(layer) }.to_bytes())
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

unsafe fn furniture_layer(layer: *mut i8) -> bool {
    // SAFETY: layer names reach this module as NUL terminated C strings.
    furniture_layer_name(unsafe { std::ffi::CStr::from_ptr(layer) }.to_bytes())
}

/// Replaces every character that is not a letter, digit, '-' or '.' with
/// '_', up to the terminator or the end of the buffer.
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

unsafe extern "C" fn part_group(
    ctx: *mut c_void,
    level: *mut Json,
    owner: *mut Json,
    layer: *mut i8,
) {
    let m: *mut Model = ctx as *mut Model;
    if (*m).fail {
        return;
    }
    let site: bool = site_layer(layer);
    let roof: bool = strncmp(layer, c"roof".as_ptr().cast_mut(), 4usize) == 0;
    let item: bool = (*text(owner, c"catalogId".as_ptr().cast_mut()) as i32) != 0
        && get(owner, c"wallId".as_ptr().cast_mut()).is_null();
    (*m).skip = (if (site as i32) != 0 {
        (!(*m).terrain as i32)
    } else {
        (if (roof as i32) != 0 {
            (!(*m).roof as i32)
        } else {
            ((((item as i32) != 0 || (furniture_layer(layer) as i32) != 0) && !(*m).furniture)
                as i32)
        })
    }) != 0;
    if ((*m).measuring as i32) != 0 || ((*m).skip as i32) != 0 {
        return;
    }
    let name: *mut i8 = object_layer((*m).p, owner, layer);
    let def: *mut Json = if strncmp(name, c"user:".as_ptr().cast_mut(), 5usize) == 0 {
        find_id(
            get((*m).p, c"userLayers".as_ptr().cast_mut()),
            name.offset(5isize),
        )
    } else {
        find_id(get(app.lib.data, c"layers".as_ptr().cast_mut()), name)
    };
    let label: *mut i8 = text(def, c"name".as_ptr().cast_mut());
    let floor0: *mut i8 = text(level, c"name".as_ptr().cast_mut());
    let mut group: [i8; 192] = [0; 192];
    format_utf8!(
        ((&raw mut group) as *mut i8),
        size_of::<[i8; 192]>(),
        c"%.88s_%.88s".as_ptr().cast_mut(),
        (if (((*floor0) as i32) != 0) {
            floor0
        } else {
            c"House".as_ptr().cast_mut()
        }),
        (if (((*label) as i32) != 0) {
            label
        } else {
            name
        })
    );
    safe_token(&mut group);
    let source: *mut Json =
        (if (item as i32) != 0 || !get(owner, c"wallId".as_ptr().cast_mut()).is_null() {
            owner
        } else {
            null_mut::<Json>()
        });
    if !(strcmp(&raw mut group as *mut i8, &raw mut (*m).group as *mut i8) == 0)
        || source != (*m).source
    {
        flush_parts(m);
    }
    (*m).source = source;
    strcpy(&raw mut (*m).group as *mut i8, &raw mut group as *mut i8);
}

unsafe fn build_model(m: *mut Model) {
    let o: *mut Json = (*m).options;
    let all: bool = !option(o, c"visibleOnly".as_ptr().cast_mut(), true);
    (*m).p = if (all as i32) != 0 {
        copy(plan())
    } else {
        plan()
    };
    if all {
        let v0: *mut Json = put((*m).p, c"layers3d".as_ptr().cast_mut(), node(OBJECT));
        let user: *mut Json = get((*m).p, c"userLayers".as_ptr().cast_mut());
        setbool(v0, c"plumbing".as_ptr().cast_mut(), true);
        setbool(v0, c"hvac".as_ptr().cast_mut(), true);
        setbool(v0, c"framing".as_ptr().cast_mut(), true);
        {
            let mut i: i32 = 0;
            while i < count(user) {
                setbool(at(user, i), c"visible3d".as_ptr().cast_mut(), true);
                i += 1;
            }
        }
    }
    (*m).terrain = option(o, c"terrain".as_ptr().cast_mut(), true);
    (*m).furniture = option(o, c"furniture".as_ptr().cast_mut(), true);
    (*m).roof = option(o, c"roof".as_ptr().cast_mut(), true);
    let finishes: bool = !(*m).measuring && (*m).cmd != STL_FILE;
    (*m).textures = (*m).cmd == GLB_FILE
        || (*m).cmd == GLTF_FILE
        || (*m).cmd == USDZ_FILE
        || (archive_model(PlanRef::from_raw(o)) as i32) != 0;
    let mut scene: Scene = Scene {
        lib: app.lib,
        plan: (*m).p,
        triangle: Triangle::new(model_face),
        user: m as *mut c_void,
        ceilings: true,
        only_level: (if (flag(o, c"currentFloorOnly".as_ptr().cast_mut()) as i32) != 0 {
            level_id()
        } else {
            null_mut::<i8>()
        }),
        glass: Triangle::new(model_glass),
        book: (if (finishes as i32) != 0 {
            (&raw mut (*m).book)
        } else {
            null_mut::<MaterialBook>()
        }),
        skip_terrain: !(*m).terrain,
        part: Some(part_group),
        ..Default::default()
    };
    scene_build(&raw mut scene);
    flush_parts(m);
    if ((*m).book.limited as i32) != 0 || (*m).bounds.triangles == 0 {
        (*m).fail = true;
    }
}

unsafe fn free_model(m: *mut Model) {
    if !(*m).store.is_null() {
        fclose((*m).store);
    }
    if (*m).p != plan() {
        drop((*m).p);
    }
    free_material_book(&raw mut (*m).book);
    free((*m).work as *mut c_void);
    free((*m).finishes as *mut c_void);
    free((*m).geometry as *mut c_void);
    free((*m).pieces as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn model_bounds(options: *mut Json, bounds: *mut ModelBounds) -> bool {
    let mut m: Model = Model {
        options: options,
        measuring: true,
        ..zeroed()
    };
    build_model(&raw mut m);
    (*bounds) = m.bounds;
    free_model(&raw mut m);
    return !m.fail;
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

unsafe fn model_scale(o: *mut Json) -> f64 {
    if is(o, c"format".as_ptr().cast_mut(), c"stl".as_ptr().cast_mut()) {
        return 25.4f64
            / clamp(
                atof(text(o, c"scale".as_ptr().cast_mut())),
                1.0f64,
                10000.0f64,
            );
    }
    return 1.0f64 / (*dxf_unit(text(o, c"units".as_ptr().cast_mut()))).scale;
}

unsafe fn flat_model(f: *mut c_void, m: *mut Model) -> bool {
    let stl: bool = (*m).cmd == STL_FILE;
    let studio: bool = (*m).cmd == STUDIO_FILE;
    let mut dxf: *mut DxfWriter = null_mut::<DxfWriter>();
    let mut ds: *mut Studio = null_mut::<Studio>();
    let scale: f64 = model_scale((*m).options);
    let mut base: V3 = times(plus((*m).bounds.lo, (*m).bounds.hi), 0.5f64);
    base.y = (*m).bounds.lo.y;
    if stl {
        let mut head: [i8; 80] = [
            79i8, 112, 101, 110, 32, 65, 114, 99, 104, 105, 116, 101, 99, 116, 44, 32, 98, 105,
            110, 97, 114, 121, 32, 83, 84, 76, 32, 105, 110, 32, 109, 105, 108, 108, 105, 109, 101,
            116, 101, 114, 115, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        fwrite(
            (&raw mut head as *mut i8) as *mut c_void,
            1usize,
            size_of::<[i8; 80]>(),
            f,
        );
        write32(f, (*m).bounds.triangles as u32);
    } else if studio {
        ds = (calloc(1usize, size_of::<Studio>()) as *mut Studio);
        if ds.is_null() {
            return false;
        }
        chunk(f, 19789u16, 0u32);
        chunk(f, 2u16, 10u32);
        write32(f, 3u32);
        chunk(f, 15677u16, 0u32);
        chunk(f, 15678u16, 10u32);
        write32(f, 3u32);
        chunk(f, 256u16, 10u32);
        let mut unit: f32 = 1.0f32;
        fwrite(&raw mut unit as *mut c_void, size_of::<f32>(), 1usize, f);
    } else {
        dxf = dxf_begin((*m).options);
        if !dxf_ready(dxf) {
            return dxf_finish(dxf, null_mut::<c_void>());
        }
    }
    let mut ok: bool = true;
    let w: *mut Work = (*m).work;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < (*m).count && (ok as i32) != 0) {
            {
                let part: *mut Piece = (*m).pieces.offset(i as isize);
                let g: Geometry = *(*m).geometry.offset((*part).geometry as isize);
                let color0: u32 = (*(*m).finishes.offset((*part).material as isize)).rgb;
                if !read_geometry(m, (*part).geometry) {
                    ok = false;
                    break 'cycle1;
                }
                if !dxf.is_null() {
                    dxf_layer(dxf, &raw mut (*part).group as *mut i8, true);
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < g.indices && (ok as i32) != 0) {
                        {
                            let mut q: [V3; 3] = [V3::default(); 3];
                            {
                                let mut k: i32 = 0;
                                while k < 3 {
                                    q[k as usize] = world_point(
                                        &*part,
                                        &(*w).v[(*w).index[(j + k) as usize] as usize],
                                    );
                                    k += 1;
                                }
                            }
                            if !dxf.is_null() {
                                ok = dxf_face(dxf, &raw mut q as *mut V3, color0);
                                {
                                    j += 3;
                                    continue 'cycle2;
                                }
                            }
                            let mut data: [f32; 12] = [0.0; 12];
                            let n: *mut f32 =
                                &raw mut (*w).v[(*w).index[j as usize] as usize].n as *mut f32;
                            data[0] = *n.offset(0isize);
                            data[1] = -(*n.offset(2isize));
                            data[2] = *n.offset(1isize);
                            {
                                let mut k: i32 = 0;
                                while k < 3 {
                                    {
                                        let mut pt0: V3 = q[k as usize];
                                        if stl {
                                            pt0 = plus(pt0, times(base, -1i32 as f64));
                                            pt0.y = fmax(0.0f64, pt0.y);
                                        }
                                        data[(3 * k + 3) as usize] = (pt0.x * scale) as f32;
                                        data[(3 * k + 4) as usize] = ((-pt0.z) * scale) as f32;
                                        data[(3 * k + 5) as usize] = (pt0.y * scale) as f32;
                                    }
                                    k += 1;
                                }
                            }
                            if stl {
                                ok = (fwrite(
                                    (&raw mut data as *mut f32) as *mut c_void,
                                    size_of::<[f32; 12]>(),
                                    1usize,
                                    f,
                                ) == 1usize);
                                write16(f, 0u16);
                            } else if !ds.is_null() {
                                let t: *mut StudioFace = (&raw mut (*ds).batch as *mut StudioFace)
                                    .offset({
                                        let old = (*ds).n;
                                        (*ds).n += 1;
                                        old
                                    } as isize);
                                (*t).rgb = color0;
                                memcpy(
                                    (&raw mut (*t).xyz as *mut f32) as *mut c_void,
                                    (&raw mut data as *mut f32).offset(3isize) as *mut c_void,
                                    size_of::<[f32; 9]>(),
                                );
                                if (*ds).n == (STUDIO_BATCH as u32) {
                                    ok = studio_flush(ds, f);
                                }
                            } else {
                                ok = false;
                            }
                        }
                        j += 3;
                    }
                }
                ok = (ok as i32) != 0 && (model_size_ok(f) as i32) != 0;
            }
            i += 1;
        }
    }
    if !dxf.is_null() {
        return dxf_finish(
            dxf,
            (if (ok as i32) != 0 {
                f
            } else {
                null_mut::<c_void>()
            }),
        );
    }
    if studio {
        ok = (ok as i32) != 0 && (studio_flush(ds, f) as i32) != 0;
        free(ds as *mut c_void);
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
    return (ok as i32) != 0 && (model_size_ok(f) as i32) != 0;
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

struct Archive {
    pub out: *mut c_void,
    pub entries: Vec<Entry>,
    pub limit: usize,
    pub crc_table: [u32; 256],
}
impl Default for Archive {
    fn default() -> Self {
        Self {
            out: null_mut(),
            entries: Vec::new(),
            limit: 0,
            crc_table: [0; 256],
        }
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

unsafe fn begin_archive(a: *mut Archive, out: *mut c_void, entries: i32) {
    (*a).out = out;
    (*a).limit = entries.max(0) as usize;
    (*a).entries = Vec::with_capacity((*a).limit);
    (*a).crc_table = crc_table();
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

unsafe fn zip_header(f: *mut c_void, e: &Entry, central: bool) {
    write_bytes(f, &zip_header_bytes(e, central));
}

unsafe fn zip_file(
    a: *mut Archive,
    name: *mut i8,
    source: *mut c_void,
    start: i32,
    mut length: i32,
) -> bool {
    // SAFETY: zip_model owns the archive and passes the only pointer to it;
    // entry names are NUL terminated C strings.
    let a: &mut Archive = unsafe { &mut *a };
    let label: &[u8] = unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes();
    let f: *mut c_void = a.out;
    if (!model_size_ok(f)
        || length <= 0
        || (length as i64) + _ftelli64(f) > (MAX_MODEL_BYTES as i64)
        || label.len() >= size_of::<[i8; 260]>()
        || a.entries.len() >= a.limit
        || fseek(source, start, 0) != 0)
    {
        return false;
    }
    let mut e: Entry = Entry {
        size: length as u32,
        offset: ftell(f) as u32,
        ..Default::default()
    };
    if !entry_name(&mut e, label) {
        return false;
    }
    a.entries.push(e);
    zip_header(f, &e, false);
    let mut crc: u32 = 4294967295u32;
    let mut bytes: [u8; 8192] = [0; 8192];
    while length > 0 {
        let n: usize = (length as usize).min(bytes.len());
        let block: &mut [u8] = &mut bytes[..n];
        if fread(block.as_mut_ptr() as *mut c_void, 1usize, n, source) != n
            || fwrite(block.as_ptr() as *mut c_void, 1usize, n, f) != n
        {
            return false;
        }
        crc = crc_update(&a.crc_table, crc, block);
        length -= n as i32;
    }
    e.crc = !crc;
    if let Some(saved) = a.entries.last_mut() {
        saved.crc = e.crc;
    }
    if fseek(f, e.offset as i32, 0) != 0 {
        return false;
    }
    zip_header(f, &e, false);
    return fseek(f, 0, 2) == 0 && (model_size_ok(f) as i32) != 0;
}

unsafe fn close_archive(a: *mut Archive, ok: bool) -> bool {
    // SAFETY: zip_model owns the archive and passes the only pointer to it.
    let a: &mut Archive = unsafe { &mut *a };
    let f: *mut c_void = a.out;
    if ok {
        let offset: i32 = ftell(f);
        for e in &a.entries {
            zip_header(f, e, true);
        }
        let size: i32 = ftell(f) - offset;
        let count: u16 = a.entries.len() as u16;
        write32(f, 101010256u32);
        write32(f, 0u32);
        write16(f, count);
        write16(f, count);
        write32(f, size as u32);
        write32(f, offset as u32);
        write16(f, 0u16);
    }
    a.entries = Vec::new();
    return (ok as i32) != 0 && (model_size_ok(f) as i32) != 0;
}

unsafe fn export_obj(obj: *mut c_void, mtl: *mut c_void, m: *mut Model, library: *mut i8) -> bool {
    fprintf(
        obj,
        c"# Open Architect, %s, Y up\n".as_ptr().cast_mut(),
        (*dxf_unit(text((*m).options, c"units".as_ptr().cast_mut()))).id,
    );
    if !mtl.is_null() {
        fprintf(obj, c"mtllib %s\n".as_ptr().cast_mut(), library);
        {
            let mut i: i32 = 0;
            while i < (*m).materials {
                {
                    let f: *mut Finish = (*m).finishes.offset(i as isize);
                    let c: u32 = if (*f).image >= 0 {
                        16777215u32
                    } else {
                        (*f).rgb
                    };
                    let spec: f64 = 0.04f64 + 0.96f64 * (*f).metal;
                    fprintf(mtl, c"newmtl mat%d\nKa 0.15 0.15 0.15\nKd %.6g %.6g %.6g\nKs %.6g %.6g %.6g\nNs %.6g\nd %.6g\nillum 2\n".as_ptr().cast_mut(), i,  (((c >> 16) &  255u32 ) as f64) / 255.0f64 ,  (((c >> 8) &  255u32 ) as f64) / 255.0f64 ,  ((c &  255u32 ) as f64) / 255.0f64 , spec, spec, spec,   (1.0f64 - (*f).rough) * (1.0f64 - (*f).rough)  * 1000.0f64 , (*f).opacity);
                    if (*f).strength > 0.0f64 {
                        fprintf(
                            mtl,
                            c"Ke %.6g %.6g %.6g\n".as_ptr().cast_mut(),
                            linear((*f).glow >> 16) * (*f).strength,
                            linear((*f).glow >> 8) * (*f).strength,
                            linear((*f).glow) * (*f).strength,
                        );
                    }
                    if (*f).image >= 0 {
                        fprintf(
                            mtl,
                            c"map_Kd textures/t%d.png\n".as_ptr().cast_mut(),
                            (*f).image,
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
    let scale: f64 = model_scale((*m).options);
    let w: *mut Work = (*m).work;
    {
        let mut i: i32 = 0;
        while i < (*m).count {
            {
                let piece: *mut Piece = (*m).pieces.offset(i as isize);
                let mat: *mut Finish = (*m).finishes.offset((*piece).material as isize);
                let g: *mut Geometry = (*m).geometry.offset((*piece).geometry as isize);
                if !read_geometry(m, (*piece).geometry) {
                    return false;
                }
                fprintf(
                    obj,
                    c"o %s_%d\ng %s\n".as_ptr().cast_mut(),
                    &raw mut (*piece).group as *mut i8,
                    i,
                    &raw mut (*piece).group as *mut i8,
                );
                if !mtl.is_null() {
                    fprintf(
                        obj,
                        c"usemtl mat%d\n".as_ptr().cast_mut(),
                        (*piece).material,
                    );
                }
                {
                    let mut j: i32 = 0;
                    while j < (*g).n {
                        {
                            let v0: *mut Vertex =
                                (&raw mut (*w).v as *mut Vertex).offset(j as isize);
                            let p: V3 = times(world_point(&*piece, &*v0), scale);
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
                                    ((((*mat).rgb >> 16) & 255u32) as f64) / 255.0f64,
                                    ((((*mat).rgb >> 8) & 255u32) as f64) / 255.0f64,
                                    (((*mat).rgb & 255u32) as f64) / 255.0f64,
                                );
                            }
                            fprintf(
                                obj,
                                c"\nvn %.9g %.9g %.9g\n".as_ptr().cast_mut(),
                                (*v0).n[0] as f64,
                                (*v0).n[1] as f64,
                                (*v0).n[2] as f64,
                            );
                            if (*mat).image >= 0 {
                                fprintf(
                                    obj,
                                    c"vt %.9g %.9g\n".as_ptr().cast_mut(),
                                    (*v0).uv[0] as f64,
                                    1.0f64 - ((*v0).uv[1] as f64),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < (*g).indices {
                        {
                            fputc(102, obj);
                            {
                                let mut k: i32 = 0;
                                while k < 3 {
                                    {
                                        let id0: i32 = (*w).index[(j + k) as usize] as i32;
                                        let v0: i32 = first + id0;
                                        if (*mat).image >= 0 {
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
                first += (*g).n;
                if (*mat).image >= 0 {
                    tex += (*g).n;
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

unsafe fn collada_source(f: *mut c_void, w: *mut Work, n: i32, i: i32, column: i32) {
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
                let v0: *mut Vertex = (&raw mut (*w).v as *mut Vertex).offset(j as isize);
                let p: *mut f32 = if column != 0 {
                    (&raw mut (*v0).n as *mut f32)
                } else {
                    (&raw mut (*v0).xyz as *mut f32)
                };
                if column == 2 {
                    fprintf(
                        f,
                        c"%.9g %.9g ".as_ptr().cast_mut(),
                        (*v0).uv[0] as f64,
                        1.0f64 - ((*v0).uv[1] as f64),
                    );
                } else {
                    fprintf(
                        f,
                        c"%.9g %.9g %.9g ".as_ptr().cast_mut(),
                        *p.offset(0isize) as f64,
                        *p.offset(1isize) as f64,
                        *p.offset(2isize) as f64,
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
                *(if column == 2 {
                    c"ST".as_ptr().cast_mut()
                } else {
                    c"XYZ".as_ptr().cast_mut()
                })
                .offset(k as isize) as i32,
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

unsafe fn collada(f: *mut c_void, m: *mut Model) -> bool {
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
    if (*m).images != 0 {
        fputs(c"<library_images>".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < (*m).images {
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
        while i < (*m).materials {
            {
                let mat: *mut Finish = (*m).finishes.offset(i as isize);
                fprintf(
                    f,
                    c"<effect id=\"effect%d\"><profile_COMMON>"
                        .as_ptr()
                        .cast_mut(),
                    i,
                );
                if (*mat).image >= 0 {
                    fprintf(f, c"<newparam sid=\"surface\"><surface type=\"2D\"><init_from>img%d</init_from></surface></newparam><newparam sid=\"sampler\"><sampler2D><source>surface</source></sampler2D></newparam>".as_ptr().cast_mut(), (*mat).image);
                }
                fputs(c"<technique sid=\"common\"><phong>".as_ptr().cast_mut(), f);
                if (*mat).strength > 0.0f64 {
                    fprintf(
                        f,
                        c"<emission><color>%.6g %.6g %.6g 1</color></emission>"
                            .as_ptr()
                            .cast_mut(),
                        linear((*mat).glow >> 16) * (*mat).strength,
                        linear((*mat).glow >> 8) * (*mat).strength,
                        linear((*mat).glow) * (*mat).strength,
                    );
                }
                fputs(c"<diffuse>".as_ptr().cast_mut(), f);
                if (*mat).image >= 0 {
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
                        linear((*mat).rgb >> 16),
                        linear((*mat).rgb >> 8),
                        linear((*mat).rgb),
                    );
                }
                let spec: f64 = 0.04f64 + 0.96f64 * (*mat).metal;
                fprintf(f, c"</diffuse><specular><color>%.6g %.6g %.6g 1</color></specular><shininess><float>%.6g</float></shininess>".as_ptr().cast_mut(), spec, spec, spec,  128.0f64 * (1.0f64 - (*mat).rough) );
                if (*mat).opacity < 1.0f64 {
                    fprintf(f, c"<transparent opaque=\"A_ONE\"><color>1 1 1 1</color></transparent><transparency><float>%.6g</float></transparency>".as_ptr().cast_mut(), (*mat).opacity);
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
        while i < (*m).materials {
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
    let w: *mut Work = (*m).work;
    {
        let mut i: i32 = 0;
        while i < (*m).unique {
            {
                let g: *mut Geometry = (*m).geometry.offset(i as isize);
                if !read_geometry(m, i) {
                    return false;
                }
                fprintf(f, c"<geometry id=\"g%d\"><mesh>\n".as_ptr().cast_mut(), i);
                {
                    let mut k: i32 = 0;
                    while k < (if (*m).images != 0 { 3 } else { 2 }) {
                        collada_source(f, w, (*g).n, i, k);
                        k += 1;
                    }
                }
                fprintf(f, c"<vertices id=\"v%d\"><input semantic=\"POSITION\" source=\"#g%d-xyz\"/></vertices><triangles count=\"%d\" material=\"surface\"><input semantic=\"VERTEX\" source=\"#v%d\" offset=\"0\"/><input semantic=\"NORMAL\" source=\"#g%d-normal\" offset=\"0\"/>".as_ptr().cast_mut(), i, i,  (*g).indices / 3 , i, i);
                if (*m).images != 0 {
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
                    while j < (*g).indices {
                        fprintf(f, c"%u ".as_ptr().cast_mut(), (*w).index[j as usize] as i32);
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
        while i < (*m).count {
            {
                let piece: *mut Piece = (*m).pieces.offset(i as isize);
                let p: V3 = (*piece).origin;
                fprintf(f, c"<node id=\"part%d\" name=\"%s_%d\"><translate>%.12g %.12g %.12g</translate><instance_geometry url=\"#g%d\"><bind_material><technique_common><instance_material symbol=\"surface\" target=\"#mat%d\">".as_ptr().cast_mut(), i,   &raw mut (*piece).group  as *mut i8 , i,  p .x,  p .y,  p .z, (*piece).geometry, (*piece).material);
                if (*(*m).finishes.offset((*piece).material as isize)).image >= 0 {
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

unsafe fn gltf_data(bin: *mut c_void, m: *mut Model) -> bool {
    let mut meshes: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*m).count {
            {
                let p: *mut Piece = (*m).pieces.offset(i as isize);
                let g: *mut Geometry = (*m).geometry.offset((*p).geometry as isize);
                {
                    let place = &raw mut (*g).textured;
                    *place = ((*place as i32)
                        | (((*(*m).finishes.offset((*p).material as isize)).image >= 0) as i32))
                        != 0;
                    *place
                };
                let mut k: i32 = (*g).first - 1;
                while k >= 0 && (*(*m).pieces.offset(k as isize)).material != (*p).material {
                    k = (*(*m).pieces.offset(k as isize)).next;
                }
                if k >= 0 {
                    (*p).mesh = (*(*m).pieces.offset(k as isize)).mesh;
                } else {
                    (*p).mesh = {
                        let old = meshes;
                        meshes += 1;
                        old
                    };
                    (*p).next = (*g).first - 1;
                    (*g).first = i + 1;
                }
            }
            i += 1;
        }
    }
    let mut accessor: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*m).unique {
            {
                let g: *mut Geometry = (*m).geometry.offset(i as isize);
                if !read_geometry(m, i) {
                    return false;
                }
                (*g).offset = ftell(bin);
                (*g).accessor = accessor;
                accessor += if ((*g).textured as i32) != 0 { 4 } else { 3 };
                let stride: i32 = if ((*g).textured as i32) != 0 { 32 } else { 24 };
                {
                    let mut j: i32 = 0;
                    while j < (*g).n {
                        {
                            let mut v0: Vertex = (*(*m).work).v[j as usize];
                            {
                                let mut k: i32 = 0;
                                while k < 3 {
                                    {
                                        v0.xyz[k as usize] =
                                            ((v0.xyz[k as usize] as f64) * 0.0254f64) as f32;
                                        if (j == 0 || v0.xyz[k as usize] < (*g).lo[k as usize]) {
                                            (*g).lo[k as usize] = v0.xyz[k as usize];
                                        }
                                        if j == 0 || v0.xyz[k as usize] > (*g).hi[k as usize] {
                                            (*g).hi[k as usize] = v0.xyz[k as usize];
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if fwrite(&raw mut v0 as *mut c_void, stride as usize, 1usize, bin)
                                != 1usize
                            {
                                return false;
                            }
                        }
                        j += 1;
                    }
                }
                if (fwrite(
                    (&raw mut (*(*m).work).index as *mut u16) as *mut c_void,
                    size_of::<u16>(),
                    (*g).indices as usize,
                    bin,
                ) != ((*g).indices as usize)
                    || !align_four(bin, 0))
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle6: while i < (*m).materials {
            {
                let mat: *mut Finish = (*m).finishes.offset(i as isize);
                if (*mat).image < 0 {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                if fseek((*m).store, (*mat).start, 0) != 0 {
                    return false;
                }
                (*mat).start = ftell(bin);
                let mut buffer: [u8; 8192] = [0; 8192];
                {
                    let mut left: i32 = (*mat).size;
                    while left > 0 {
                        let n: usize =
                            (if (left < ((size_of::<[u8; 8192]>() / size_of::<u8>()) as i32)) {
                                (left as usize)
                            } else {
                                size_of::<[u8; 8192]>()
                            });
                        if fread(
                            (&raw mut buffer as *mut u8) as *mut c_void,
                            1usize,
                            n,
                            (*m).store,
                        ) != n
                            || fwrite((&raw mut buffer as *mut u8) as *mut c_void, 1usize, n, bin)
                                != n
                        {
                            return false;
                        }
                        left -= n as i32;
                    }
                }
                if !align_four(bin, 0) {
                    return false;
                }
            }
            i += 1;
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

unsafe fn gltf_material(f: *mut c_void, m: *mut Model, i: i32) {
    let t: *mut Finish = (*m).finishes.offset(i as isize);
    let def: *mut Json = (if (*t).map >= 0 {
        (*(*m).book.maps.offset((*t).map as isize)).def
    } else {
        null_mut::<Json>()
    });
    let name: *mut i8 = text(def, c"name".as_ptr().cast_mut());
    if ((*name as i32) != 0 && strlen(name) < 512usize) {
        let j: *mut Json = string_value(name);
        let s: *mut i8 = encode(j);
        fprintf(f, c"{\"name\":%s,".as_ptr().cast_mut(), s);
        free(s as *mut c_void);
        drop(j);
    } else {
        fprintf(
            f,
            c"{\"name\":\"Color %06X\",".as_ptr().cast_mut(),
            (*t).rgb,
        );
    }
    fputs(c"\"doubleSided\":true,".as_ptr().cast_mut(), f);
    if (((*t).alpha as i32) != 0 || (*t).opacity < 1.0f64) {
        fputs(c"\"alphaMode\":\"BLEND\",".as_ptr().cast_mut(), f);
    }
    if (*t).strength > 0.0f64 {
        let a: f64 = fmin(1.0f64, (*t).strength);
        fprintf(
            f,
            c"\"emissiveFactor\":[%.7g,%.7g,%.7g],".as_ptr().cast_mut(),
            a * linear((*t).glow >> 16),
            a * linear((*t).glow >> 8),
            a * linear((*t).glow),
        );
    }
    fputs(c"\"pbrMetallicRoughness\":{".as_ptr().cast_mut(), f);
    if (*t).image >= 0 {
        fprintf(
            f,
            c"\"baseColorTexture\":{\"index\":%d},".as_ptr().cast_mut(),
            (*t).image,
        );
    }
    let c: u32 = if (*t).image >= 0 {
        16777215u32
    } else {
        (*t).rgb
    };
    fprintf(f, c"\"baseColorFactor\":[%.9g,%.9g,%.9g,%.7g],\"metallicFactor\":%.7g,\"roughnessFactor\":%.7g}}".as_ptr().cast_mut(), linear( c >> 16 ), linear( c >> 8 ), linear(c), (*t).opacity, (*t).metal, (*t).rough);
}

unsafe fn gltf_output(f: *mut c_void, bin: *mut c_void, m: *mut Model) -> bool {
    let glb: bool = (*m).cmd == GLB_FILE;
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
        while i < (*m).count {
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
        while i < (*m).count {
            {
                let p: *mut Piece = (*m).pieces.offset(i as isize);
                let t: V3 = times((*p).origin, 0.0254f64);
                fprintf(
                    f,
                    c",{\"name\":\"%s_%d\",\"mesh\":%d,\"translation\":[%.12g,%.12g,%.12g]}"
                        .as_ptr()
                        .cast_mut(),
                    &raw mut (*p).group as *mut i8,
                    i,
                    (*p).mesh,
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
        'cycle3: while i < (*m).count {
            {
                let p: *mut Piece = (*m).pieces.offset(i as isize);
                if (*p).mesh != next {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                next += 1;
                let g: *mut Geometry = (*m).geometry.offset((*p).geometry as isize);
                let n: i32 = (*g).accessor;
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
                if (*g).textured {
                    fprintf(f, c",\"TEXCOORD_0\":%d".as_ptr().cast_mut(), n + 2);
                }
                fprintf(
                    f,
                    c"},\"indices\":%d,\"material\":%d}]}".as_ptr().cast_mut(),
                    n + (if ((*g).textured as i32) != 0 { 3 } else { 2 }),
                    (*p).material,
                );
            }
            i += 1;
        }
    }
    fputs(c"],\"materials\":[".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (*m).materials {
            {
                if i != 0 {
                    fputc(44, f);
                }
                gltf_material(f, m, i);
            }
            i += 1;
        }
    }
    if (*m).images != 0 {
        fputs(c"],\"textures\":[".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < (*m).images {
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
            while i < (*m).images {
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
                    2 * (*m).unique + i,
                );
                i += 1;
            }
        }
    }
    fputs(c"],\"accessors\":[".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (*m).unique {
            {
                let g: *mut Geometry = (*m).geometry.offset(i as isize);
                let view: i32 = 2 * i;
                fprintf(f, c"%s{\"bufferView\":%d,\"componentType\":5126,\"count\":%d,\"type\":\"VEC3\",\"min\":[%.9g,%.9g,%.9g],\"max\":[%.9g,%.9g,%.9g]},{\"bufferView\":%d,\"byteOffset\":12,\"componentType\":5126,\"count\":%d,\"type\":\"VEC3\"},".as_ptr().cast_mut(),  if  i != 0  { c",".as_ptr().cast_mut() } else { c"".as_ptr().cast_mut() } , view, (*g).n,   *(( &raw mut (*g).lo  as *mut f32)).offset(0isize)  as f64 ,   *(( &raw mut (*g).lo  as *mut f32)).offset(1isize)  as f64 ,   *(( &raw mut (*g).lo  as *mut f32)).offset(2isize)  as f64 ,   *(( &raw mut (*g).hi  as *mut f32)).offset(0isize)  as f64 ,   *(( &raw mut (*g).hi  as *mut f32)).offset(1isize)  as f64 ,   *(( &raw mut (*g).hi  as *mut f32)).offset(2isize)  as f64 , view, (*g).n);
                if (*g).textured {
                    fprintf(f, c"{\"bufferView\":%d,\"byteOffset\":24,\"componentType\":5126,\"count\":%d,\"type\":\"VEC2\"},".as_ptr().cast_mut(), view, (*g).n);
                }
                fprintf(
                    f,
                    c"{\"bufferView\":%d,\"componentType\":5123,\"count\":%d,\"type\":\"SCALAR\"}"
                        .as_ptr()
                        .cast_mut(),
                    view + 1,
                    (*g).indices,
                );
            }
            i += 1;
        }
    }
    fputs(c"],\"bufferViews\":[".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (*m).unique {
            {
                let g: *mut Geometry = (*m).geometry.offset(i as isize);
                let stride: i32 = if ((*g).textured as i32) != 0 { 32 } else { 24 };
                let size: i32 = (*g).n * stride;
                fprintf(f, c"%s{\"buffer\":0,\"byteOffset\":%d,\"byteLength\":%d,\"byteStride\":%d,\"target\":34962},{\"buffer\":0,\"byteOffset\":%d,\"byteLength\":%d,\"target\":34963}".as_ptr().cast_mut(),  if  i != 0  { c",".as_ptr().cast_mut() } else { c"".as_ptr().cast_mut() } , (*g).offset, size, stride,  (*g).offset + size ,  2 * (*g).indices );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*m).materials {
            {
                let mat: *mut Finish = (*m).finishes.offset(i as isize);
                if (*mat).image >= 0 {
                    fprintf(
                        f,
                        c",{\"buffer\":0,\"byteOffset\":%ld,\"byteLength\":%ld}"
                            .as_ptr()
                            .cast_mut(),
                        (*mat).start,
                        (*mat).size,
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

unsafe fn usd_material(f: *mut c_void, mat: *mut Finish, id0: i32) {
    fprintf(f, c"def Material \"Mat%d\" {\n token outputs:surface.connect = </House/Looks/Mat%d/Surface.outputs:surface>\n def Shader \"Surface\" {\n  uniform token info:id = \"UsdPreviewSurface\"\n  float inputs:metallic = %.7g\n  float inputs:roughness = %.7g\n".as_ptr().cast_mut(), id0, id0, (*mat).metal, (*mat).rough);
    if (*mat).image < 0 {
        fprintf(
            f,
            c"  color3f inputs:diffuseColor = (%.8g,%.8g,%.8g)\n"
                .as_ptr()
                .cast_mut(),
            linear((*mat).rgb >> 16),
            linear((*mat).rgb >> 8),
            linear((*mat).rgb),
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
    if (*mat).alpha {
        fprintf(
            f,
            c"  float inputs:opacity.connect = </House/Looks/Mat%d/Color.outputs:a>\n"
                .as_ptr()
                .cast_mut(),
            id0,
        );
    } else if (*mat).opacity < 1.0f64 {
        fprintf(
            f,
            c"  float inputs:opacity = %.7g\n".as_ptr().cast_mut(),
            (*mat).opacity,
        );
    }
    if (*mat).strength > 0.0f64 {
        fprintf(
            f,
            c"  color3f inputs:emissiveColor = (%.8g,%.8g,%.8g)\n"
                .as_ptr()
                .cast_mut(),
            linear((*mat).glow >> 16) * (*mat).strength,
            linear((*mat).glow >> 8) * (*mat).strength,
            linear((*mat).glow) * (*mat).strength,
        );
    }
    fputs(c"  token outputs:surface\n }\n".as_ptr().cast_mut(), f);
    if (*mat).image >= 0 {
        fprintf(f, c" def Shader \"UV\" {\n  uniform token info:id = \"UsdPrimvarReader_float2\"\n  string inputs:varname = \"st\"\n  float2 outputs:result\n }\n def Shader \"Color\" {\n  uniform token info:id = \"UsdUVTexture\"\n  asset inputs:file = @textures/t%d.png@\n  token inputs:sourceColorSpace = \"sRGB\"\n  token inputs:wrapS = \"repeat\"\n  token inputs:wrapT = \"repeat\"\n  float2 inputs:st.connect = </House/Looks/Mat%d/UV.outputs:result>\n  float4 inputs:scale = (1,1,1,%.7g)\n  float3 outputs:rgb\n  float outputs:a\n }\n".as_ptr().cast_mut(), (*mat).image, id0, (*mat).opacity);
    }
    fputs(c"}\n".as_ptr().cast_mut(), f);
}

unsafe fn usd_shape(f: *mut c_void, m: *mut Model, index: i32) -> bool {
    let g: *mut Geometry = (*m).geometry.offset(index as isize);
    let w: *mut Work = (*m).work;
    if !read_geometry(m, index) {
        return false;
    }
    fputs(c" uniform token subdivisionScheme = \"none\"\n uniform bool doubleSided = true\n int[] faceVertexCounts = [".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (*g).indices {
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
        while i < (*g).indices {
            fprintf(
                f,
                c"%s%u".as_ptr().cast_mut(),
                if i != 0 {
                    c",".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
                (*w).index[i as usize] as i32,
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
                    while i < (*g).n {
                        {
                            let p: *mut f32 = if k != 0 {
                                (&raw mut (*w).v[i as usize].n as *mut f32)
                            } else {
                                (&raw mut (*w).v[i as usize].xyz as *mut f32)
                            };
                            fprintf(
                                f,
                                c"%s(%.9g,%.9g,%.9g)".as_ptr().cast_mut(),
                                if i != 0 {
                                    c",".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                                s * (*p.offset(0isize) as f64),
                                s * (*p.offset(1isize) as f64),
                                s * (*p.offset(2isize) as f64),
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
    if (*g).textured {
        fputs(c" texCoord2f[] primvars:st = [".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < (*g).n {
                {
                    let t: *mut f32 = &raw mut (*w).v[i as usize].uv as *mut f32;
                    fprintf(
                        f,
                        c"%s(%.9g,%.9g)".as_ptr().cast_mut(),
                        if i != 0 {
                            c",".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        *t.offset(0isize) as f64,
                        1.0f64 - (*t.offset(1isize) as f64),
                    );
                }
                i += 1;
            }
        }
        fputs(c"] (interpolation = \"vertex\")\n".as_ptr().cast_mut(), f);
    }
    return model_size_ok(f);
}

unsafe fn usd_model(f: *mut c_void, m: *mut Model) -> bool {
    fputs(c"#usda 1.0\n(\n defaultPrim = \"House\"\n metersPerUnit = 1\n upAxis = \"Y\"\n)\ndef Xform \"House\" {\ndef Scope \"Looks\" {\n".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (*m).materials {
            usd_material(f, (*m).finishes.offset(i as isize), i);
            i += 1;
        }
    }
    fputs(c"}\n".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < (*m).count {
            {
                let p: *mut Piece = (*m).pieces.offset(i as isize);
                {
                    let place = &raw mut (*(*m).geometry.offset((*p).geometry as isize)).textured;
                    *place = ((*place as i32)
                        | (((*(*m).finishes.offset((*p).material as isize)).image >= 0) as i32))
                        != 0;
                    *place
                };
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*m).count {
            {
                let p: *mut Piece = (*m).pieces.offset(i as isize);
                let mat: *mut Finish = (*m).finishes.offset((*p).material as isize);
                let g: *mut Geometry = (*m).geometry.offset((*p).geometry as isize);
                let t: V3 = times((*p).origin, 0.0254f64);
                fprintf(f, c"def Xform \"Part%d\" (\n displayName = \"%s\"\n prepend apiSchemas = [\"MaterialBindingAPI\"]\n) {\n double3 xformOp:translate = (%.12g,%.12g,%.12g)\n uniform token[] xformOpOrder = [\"xformOp:translate\"]\n rel material:binding = </House/Looks/Mat%d>\n".as_ptr().cast_mut(), i,   &raw mut (*p).group  as *mut i8 ,  t .x,  t .y,  t .z, (*p).material);
                if (*g).first != 0 {
                    fprintf(f, c" def Mesh \"Shape\" (\n  prepend references = </House/Part%d/Shape>\n ) {\n".as_ptr().cast_mut(),  (*g).first - 1 );
                } else {
                    fputs(c" def Mesh \"Shape\" {\n".as_ptr().cast_mut(), f);
                    if !usd_shape(f, m, (*p).geometry) {
                        return false;
                    }
                    (*g).first = i + 1;
                }
                fprintf(f, c"  color3f[] primvars:displayColor = [(%.8g,%.8g,%.8g)] (interpolation = \"constant\")\n }\n}\n".as_ptr().cast_mut(), linear( (*mat).rgb >> 16 ), linear( (*mat).rgb >> 8 ), linear((*mat).rgb));
            }
            i += 1;
        }
    }
    fputs(c"}\n".as_ptr().cast_mut(), f);
    return model_size_ok(f);
}

unsafe fn zip_model(f: *mut c_void, m: *mut Model, stem: *mut i8) -> bool {
    let mut a: Archive = Archive::default();
    let file: *mut c_void = scratch_stream();
    if file.is_null() {
        return false;
    }
    let usd: bool = (*m).cmd == USDZ_FILE;
    let obj: bool = (*m).cmd == OBJ_FILE;
    begin_archive(&raw mut a, f, (*m).images + 2);
    let mut main_name: [i8; 256] = [0; 256];
    let mut mtl: [i8; 256] = [0; 256];
    format_utf8!(
        ((&raw mut main_name) as *mut i8),
        size_of::<[i8; 256]>(),
        c"%.240s.%s".as_ptr().cast_mut(),
        (if ((usd as i32) != 0) {
            c"House".as_ptr().cast_mut()
        } else {
            stem
        }),
        (if ((usd as i32) != 0) {
            c"usda".as_ptr().cast_mut()
        } else {
            (if ((obj as i32) != 0) {
                c"obj".as_ptr().cast_mut()
            } else {
                c"dae".as_ptr().cast_mut()
            })
        })
    );
    format_utf8!(
        ((&raw mut mtl) as *mut i8),
        size_of::<[i8; 256]>(),
        c"%.240s.mtl".as_ptr().cast_mut(),
        stem
    );
    let library: *mut c_void = (if (obj as i32) != 0 {
        scratch_stream()
    } else {
        null_mut::<c_void>()
    });
    let mut ok: bool = (if (usd as i32) != 0 {
        (usd_model(file, m) as i32)
    } else {
        (if (obj as i32) != 0 {
            ((!library.is_null()
                && (export_obj(file, library, m, &raw mut mtl as *mut i8) as i32) != 0)
                as i32)
        } else {
            (collada(file, m) as i32)
        })
    }) != 0;
    ok = (ok as i32) != 0
        && (zip_file(
            &raw mut a,
            &raw mut main_name as *mut i8,
            file,
            0,
            ftell(file),
        ) as i32)
            != 0;
    if !library.is_null() {
        ok = (ok as i32) != 0
            && (zip_file(
                &raw mut a,
                &raw mut mtl as *mut i8,
                library,
                0,
                ftell(library),
            ) as i32)
                != 0;
        fclose(library);
    }
    {
        let mut i: i32 = 0;
        'cycle1: while (i < (*m).materials && (ok as i32) != 0) {
            {
                let mat: *mut Finish = (*m).finishes.offset(i as isize);
                if (*mat).image < 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut name: [i8; 64] = [0; 64];
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"textures/t%d.png".as_ptr().cast_mut(),
                    (*mat).image,
                );
                ok = zip_file(
                    &raw mut a,
                    &raw mut name as *mut i8,
                    (*m).store,
                    (*mat).start,
                    (*mat).size,
                );
            }
            i += 1;
        }
    }
    fclose(file);
    return close_archive(&raw mut a, ok);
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

unsafe fn obj_pair(obj: *mut c_void, tmp: *mut u16, path: *mut u16, m: *mut Model) -> bool {
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Pair {
        pub name: [u16; 32768],
        pub stage: [u16; 32768],
        pub previous: [u16; 32768],
    }
    let p: *mut Pair = (resize(null_mut::<c_void>(), size_of::<Pair>()) as *mut Pair);
    let mut leaf: [i8; 1024] = [0; 1024];
    let mut ok: bool = ((companion_name(&raw mut (*p).name as *mut u16, path) as i32) != 0
        && WideCharToMultiByte(
            65001u32,
            0u32,
            filename_part(&raw mut (*p).name as *mut u16),
            -1i32,
            &raw mut leaf as *mut i8,
            (size_of::<[i8; 1024]>() as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) > 0);
    let mtl: *mut c_void = (if (ok as i32) != 0 {
        saving(
            &raw mut (*p).name as *mut u16,
            &raw mut (*p).stage as *mut u16,
        )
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
        && (flag((*m).options, c"replaceMaterial".as_ptr().cast_mut()) as i32) != 0
        && GetFileAttributesW(&raw mut (*p).name as *mut u16) != (-1i32 as u32)
    {
        wcscpy(
            &raw mut (*p).previous as *mut u16,
            &raw mut (*p).stage as *mut u16,
        );
        wcscpy(
            wcsrchr(&raw mut (*p).previous as *mut u16, 46u16),
            wide_ptr!(".old"),
        );
        ok = (GetFileAttributesW(&raw mut (*p).name as *mut u16) & (((16 | 1) | 1024) as u32)) == 0
            && MoveFileExW(
                &raw mut (*p).name as *mut u16,
                &raw mut (*p).previous as *mut u16,
                8u32,
            ) != 0;
        backed = ok;
    }
    if ok {
        installed = MoveFileExW(
            &raw mut (*p).stage as *mut u16,
            &raw mut (*p).name as *mut u16,
            8u32,
        ) != 0;
    }
    ok = (installed as i32) != 0 && MoveFileExW(tmp, path, (8 | 1) as u32) != 0;
    if !ok {
        if installed {
            DeleteFileW(&raw mut (*p).name as *mut u16);
        } else if created {
            DeleteFileW(&raw mut (*p).stage as *mut u16);
        }
        if backed {
            MoveFileExW(
                &raw mut (*p).previous as *mut u16,
                &raw mut (*p).name as *mut u16,
                8u32,
            );
        }
        DeleteFileW(tmp);
    } else if backed {
        DeleteFileW(&raw mut (*p).previous as *mut u16);
    }
    free(p as *mut c_void);
    return ok;
}

unsafe fn write_scene(f: *mut c_void, m: *mut Model, path: *mut u16) -> bool {
    if (archive_model(PlanRef::from_raw((*m).options)) as i32) != 0 || (*m).cmd == USDZ_FILE {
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
        return zip_model(
            f,
            m,
            if n != 0 {
                (&raw mut name as *mut i8)
            } else {
                c"House".as_ptr().cast_mut()
            },
        );
    }
    if (*m).cmd == GLB_FILE || (*m).cmd == GLTF_FILE {
        let bin: *mut c_void = scratch_stream();
        if bin.is_null() {
            return false;
        }
        let ok: bool = gltf_output(f, bin, m);
        fclose(bin);
        return ok;
    }
    if (*m).cmd == DAE_FILE {
        return collada(f, m);
    }
    if (*m).cmd == OBJ_FILE {
        return export_obj(f, null_mut::<c_void>(), m, null_mut::<i8>());
    }
    return flat_model(f, m);
}

#[no_mangle]
pub unsafe extern "C" fn save_model(path: *mut u16, options: *mut Json) -> bool {
    let type_: *mut ModelFormat = model_format(options);
    if type_.is_null() {
        return false;
    }
    let mut out: FileOutput = FileOutput::default();
    let f: *mut c_void = begin_output(&raw mut out, path);
    if f.is_null() {
        return false;
    }
    let mut m: Model = Model {
        options: options,
        cmd: (*type_).command,
        work: (calloc(1usize, size_of::<Work>()) as *mut Work),
        store: scratch_stream(),
        ..zeroed()
    };
    if !m.work.is_null() && !m.store.is_null() {
        build_model(&raw mut m);
    } else {
        m.fail = true;
    }
    let mut ok: bool = false;
    let ext: *mut u16 = wcsrchr(filename_part(path), 46u16);
    if !m.fail
        && m.cmd == OBJ_FILE
        && !archive_model(PlanRef::from_raw(options))
        && !ext.is_null()
        && _wcsicmp(ext, wide_ptr!(".obj")) == 0
    {
        ok = obj_pair(f, out.temp, path, &raw mut m);
        free(out.temp as *mut c_void);
    } else {
        ok = end_output(
            &raw mut out,
            !m.fail && (write_scene(f, &raw mut m, path) as i32) != 0,
        );
    }
    free_model(&raw mut m);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ModelDialog {
    pub base: *mut Json,
    pub box_: ModelBounds,
    pub mask: u32,
    pub valid: bool,
}
unsafe extern "C" fn model_edit(h: *mut c_void, edits: *mut Json, user: *mut c_void) {
    let ui: *mut ModelDialog = user as *mut ModelDialog;
    let o: *mut Json = copy((*ui).base);
    merge_fields(o, edits);
    let mut mask: u32 = 32u32;
    let mut keys: [*mut i8; 5] = [
        c"terrain".as_ptr().cast_mut(),
        c"furniture".as_ptr().cast_mut(),
        c"roof".as_ptr().cast_mut(),
        c"visibleOnly".as_ptr().cast_mut(),
        c"currentFloorOnly".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            if flag(o, keys[i as usize]) {
                mask |= 1u32 << i;
            }
            i += 1;
        }
    }
    if mask != (*ui).mask {
        (*ui).valid = model_bounds(o, &raw mut (*ui).box_);
        (*ui).mask = mask;
    }
    let dxf: bool = is(o, c"format".as_ptr().cast_mut(), c"dxf".as_ptr().cast_mut());
    let stl: bool = is(o, c"format".as_ptr().cast_mut(), c"stl".as_ptr().cast_mut());
    let obj: bool = is(o, c"format".as_ptr().cast_mut(), c"obj".as_ptr().cast_mut());
    enable_inspector_field(
        h,
        c"units".as_ptr().cast_mut(),
        (obj as i32) != 0
            || (dxf as i32) != 0
            || (is(o, c"format".as_ptr().cast_mut(), c"3ds".as_ptr().cast_mut()) as i32) != 0,
    );
    enable_inspector_field(h, c"scale".as_ptr().cast_mut(), stl);
    enable_inspector_field(
        h,
        c"zip".as_ptr().cast_mut(),
        (obj as i32) != 0
            || (is(o, c"format".as_ptr().cast_mut(), c"dae".as_ptr().cast_mut()) as i32) != 0,
    );
    enable_inspector_field(h, c"dwg".as_ptr().cast_mut(), dxf);
    enable_inspector_field(
        h,
        c"dwgVersion".as_ptr().cast_mut(),
        (dxf as i32) != 0 && (flag(o, c"dwg".as_ptr().cast_mut()) as i32) != 0,
    );
    let mut info: [u16; 256] = [0; 256];
    if !(*ui).valid {
        wcscpy(
            &raw mut info as *mut u16,
            wide_ptr!("No 3D geometry to export with these settings."),
        );
    } else {
        let size: V3 = plus((*ui).box_.hi, times((*ui).box_.lo, -1i32 as f64));
        if stl {
            let mm: V3 = times(size, model_scale(o));
            swprintf(
                &raw mut info as *mut u16,
                (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("Print size   %.1f x %.1f x %.1f mm high"),
                mm.x,
                mm.z,
                mm.y,
            );
        } else {
            let mut l: [i8; 64] = [0; 64];
            let mut w: [i8; 64] = [0; 64];
            let mut z: [i8; 64] = [0; 64];
            let mut data: [i8; 256] = [0; 256];
            plan_length(&raw mut l as *mut i8, size.x, plan());
            plan_length(&raw mut w as *mut i8, size.z, plan());
            plan_length(&raw mut z as *mut i8, size.y, plan());
            snprintf(
                &raw mut data as *mut i8,
                size_of::<[i8; 256]>(),
                c"%s x %s x %s high    %d triangles".as_ptr().cast_mut(),
                &raw mut l as *mut i8,
                &raw mut w as *mut i8,
                &raw mut z as *mut i8,
                (*ui).box_.triangles,
            );
            wide(
                &raw mut info as *mut u16,
                ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                &raw mut data as *mut i8,
            );
        }
    }
    SetDlgItemTextW(h, 13, &raw mut info as *mut u16);
    EnableWindow(GetDlgItem(h, 1), (*ui).valid as i32);
    drop(o);
}

unsafe fn choose_model_path(o: *mut Json, converter: *mut u16) -> bool {
    let type_: *mut ModelFormat = model_format(o);
    if type_.is_null() {
        return false;
    }
    let dwg: bool =
        (*type_).command == DXF3D_FILE && (flag(o, c"dwg".as_ptr().cast_mut()) as i32) != 0;
    let zip: bool = archive_model(PlanRef::from_raw(o));
    if (dwg as i32) != 0 && (*converter) == 0 {
        notice(wide_ptr!(
            "DWG requires ODA File Converter. Install it in Program Files or export a 3D DXF."
        ));
        return true;
    }
    let ext: *mut u16 = if (dwg as i32) != 0 {
        wide_ptr!(".dwg")
    } else {
        (if (zip as i32) != 0 {
            wide_ptr!(".zip")
        } else {
            (*type_).extension
        })
    };
    let filter: *mut u16 = if (dwg as i32) != 0 {
        wide_ptr!("AutoCAD drawing (*.dwg)\0*.dwg\0")
    } else {
        (if (zip as i32) != 0 {
            wide_ptr!("Model and textures (*.zip)\0*.zip\0")
        } else {
            (*type_).filter
        })
    };
    let path: *mut u16 = file_buffer();
    export_filename(path, null_mut::<i8>(), c"3D".as_ptr().cast_mut(), ext);
    let mut ok: bool = true;
    if select_file(path, true, ext.offset(1isize), filter) {
        let mut write: bool = true;
        if !zip && (*type_).command == OBJ_FILE {
            let mtl: *mut u16 = file_buffer();
            ok = companion_name(mtl, path);
            if (ok as i32) != 0 && GetFileAttributesW(mtl) != (-1i32 as u32) {
                let mut msg: [u16; 1024] = [0; 1024];
                swprintf(
                    &raw mut msg as *mut u16,
                    (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("Replace the existing material file %.900ls as well?"),
                    filename_part(mtl),
                );
                write = native_prompt(
                    app.main,
                    &raw mut msg as *mut u16,
                    wide_ptr!("Export 3D Model"),
                    ((4 | 48) | 256) as u32,
                ) == 6;
                setbool(o, c"replaceMaterial".as_ptr().cast_mut(), write);
            }
            free(mtl as *mut c_void);
        }
        if (ok as i32) != 0 && (write as i32) != 0 {
            let before: *mut c_void = SetCursor(LoadCursorW(
                null_mut::<c_void>(),
                (32514u16 as u64) as *mut u16,
            ));
            ok = (if (dwg as i32) != 0 {
                (save_dwg(converter, path, o) as i32)
            } else {
                (save_model(path, o) as i32)
            }) != 0;
            SetCursor(before);
        }
    }
    free(path as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn export_model(command: i32) -> bool {
    static mut saved: *mut i8 = null_mut::<i8>();
    let o: *mut Json = if !saved.is_null() {
        parse(saved, strlen(saved))
    } else {
        model_options(command)
    };
    if o.is_null() {
        return false;
    }
    if command != MODEL_EXPORT {
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[ModelFormat; 8]>() / size_of::<ModelFormat>()) as i32)) {
                if formats[i as usize].command == command {
                    setstr(o, c"format".as_ptr().cast_mut(), formats[i as usize].name);
                }
                i += 1;
            }
        }
    }
    let mut converter: [u16; 260] = [0; 260];
    if !find_converter(&raw mut converter as *mut u16) {
        converter[0] = 0u16;
    }
    let mut fields: [Setting; 13] = [Setting { page: wide_ptr!("Format"), path: c"format".as_ptr().cast_mut(), label: wide_ptr!("Model format"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"glb=Binary glTF (.glb)|gltf=glTF with embedded textures (.gltf)|dae=COLLADA (.dae)|obj=Wavefront OBJ + MTL|3ds=3D Studio (.3ds)|dxf=AutoCAD 3D DWG/DXF|stl=STL for 3D printing|usdz=USDZ for AR Quick Look".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"units".as_ptr().cast_mut(), label: wide_ptr!("OBJ, 3DS and CAD units"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"m=Meters|cm=Centimeters|mm=Millimeters|in=Inches|ft=Feet".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"scale".as_ptr().cast_mut(), label: wide_ptr!("STL print scale"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"1=Full size (1:1)|24=1:24|48=1:48|50=1:50|96=1:96|100=1:100|200=1:200".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"zip".as_ptr().cast_mut(), label: wide_ptr!("ZIP with textures (OBJ, DAE)"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"dwg".as_ptr().cast_mut(), label:  if  ( *( &raw mut converter  as *mut u16)  as i32) != 0  { wide_ptr!("Save as DWG (ODA)") } else { wide_ptr!("DWG (needs ODA)") } , type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"dwgVersion".as_ptr().cast_mut(), label: wide_ptr!("DWG version"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"ACAD2018=AutoCAD 2018|ACAD2013=AutoCAD 2013|ACAD2010=AutoCAD 2010|ACAD2007=AutoCAD 2007|ACAD2004=AutoCAD 2004|ACAD2000=AutoCAD 2000".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"_zip".as_ptr().cast_mut(), label: wide_ptr!("Without ZIP"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"OBJ + MTL or DAE, colors only.".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Include"), path: c"terrain".as_ptr().cast_mut(), label: wide_ptr!("Terrain, site and plants"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Include"), path: c"furniture".as_ptr().cast_mut(), label: wide_ptr!("Furniture, fixtures, cabinets"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Include"), path: c"roof".as_ptr().cast_mut(), label: wide_ptr!("Roof"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Include"), path: c"visibleOnly".as_ptr().cast_mut(), label: wide_ptr!("Visible 3D layers only"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Include"), path: c"currentFloorOnly".as_ptr().cast_mut(), label: wide_ptr!("Current floor only"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Include"), path: c"_floor".as_ptr().cast_mut(), label: wide_ptr!("Current floor"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(floor_data(), c"name".as_ptr().cast_mut()), ..Default::default() }];
    let mut state: ModelDialog = ModelDialog {
        base: o,
        ..Default::default()
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Export 3D Model"),
        target: o,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 13]>() / size_of::<Setting>()) as i32),
        owner: app.main,
        ..Default::default()
    };
    ui.context = &raw mut state as *mut c_void;
    ui.on_edit = Some(model_edit);
    let mut ok: bool = true;
    if (inspect_settings(&raw mut ui) as i32) != 0 && (state.valid as i32) != 0 {
        free(saved as *mut c_void);
        saved = encode(o);
        ok = choose_model_path(o, &raw mut converter as *mut u16);
    }
    drop(o);
    return ok;
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn zeroed_work() -> Box<Work> {
        let layout = std::alloc::Layout::new::<Work>();
        // SAFETY: Work is plain integers and floats, so all zero bytes are a
        // valid value, and the block is too large to build on the stack.
        unsafe {
            let raw = std::alloc::alloc_zeroed(layout).cast::<Work>();
            assert!(!raw.is_null());
            Box::from_raw(raw)
        }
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
        // SAFETY: Vertex is eight f32 values with no padding.
        let raw = unsafe {
            std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(&v))
        };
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
        let mut stream = vertex_stream(&v);
        assert!(same_bytes(&raw[..40], &mut stream));
        assert!(same_bytes(&raw[40..], &mut stream));
        assert!(!same_bytes(&[0], &mut stream));
    }

    #[test]
    fn welding_reuses_bitwise_equal_vertices() {
        let mut w = zeroed_work();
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
}
