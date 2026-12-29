//! The stock models are individually compressed so viewing one model never
//! requires expanding the entire library. The metadata is compiled once into
//! a breadth-first tree with an interned, NUL-terminated string pool.
use std::collections::{HashMap, HashSet};
use std::ffi::{c_void, CStr};
use std::path::Path;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::{env, fs};

// Use exactly the same JSON parser (including numeric spellings) as the editor.
// The build host does not load the application's Win32 or graphics modules.
type Kind = i32;
const NIL: Kind = 0;
const J_BOOL: Kind = 1;
const NUMBER: Kind = 2;
const STRING: Kind = 3;
const ARRAY: Kind = 4;
const OBJECT: Kind = 5;
#[repr(C)]
struct Json {
    key: *mut i8,
    value: *mut i8,
    number: f64,
    kind: Kind,
    n: i32,
    cap: i32,
    child: *mut *mut Json,
}
mod files {
    pub unsafe fn drop_catalog(_: *mut super::Json) {
        unreachable!("Only the editor loads compiled catalogs")
    }
}
#[allow(dead_code)]
#[path = "../src/json.rs"]
mod json;

#[path = "assemblies.rs"]
mod assemblies;
#[path = "casework.rs"]
mod casework;
#[path = "components.rs"]
mod components;
#[path = "finishes.rs"]
mod finishes;
#[path = "landscaping.rs"]
mod landscaping;
#[path = "../src/inventory.rs"]
mod inventory;
#[path = "x_cabinets.rs"]
mod x_cabinets;
#[path = "x_finishes.rs"]
mod x_finishes;
#[path = "x_openings.rs"]
mod x_openings;
#[path = "x_plants.rs"]
mod x_plants;
#[path = "x_trim.rs"]
mod x_trim;

// Validate the destination as well as the count. A second copy of one
// preset must never compensate for a missing preset with the same label.
fn verify_inventory(root: json::PlanRef<'_>) {
    use inventory::Destination::*;
    let mut assets = HashMap::new();
    for (collection, dest) in [
        (root.field(c"items"), Object),
        (root.field(c"materials"), Material),
        (root.field(c"styles"), Opening),
        (root.property(c"trim.profiles"), Trim),
    ] {
        for asset in collection.children() {
            let id = asset.id().to_str().unwrap();
            if id.starts_with("x18-") {
                assert!(assets.insert(id, dest).is_none(), "Repeated asset {id}");
                if matches!(dest, Object | Material) {
                    assert_eq!(asset.key(), Some(asset.id()));
                }
            }
        }
    }
    let mut ids = HashSet::new();
    let mut commands = 0;
    for row in inventory::rows() {
        assert!(ids.insert(row.uuid), "Repeated inventory key {}", row.uuid);
        assert!(!row.label().is_empty() && !row.path().is_empty());
        assert!(row.aliases.len() <= 1024, "Oversized search aliases for {}", row.uuid);
        match row.destination() {
            Block | Annotation | Surface | Preset => commands += 1,
            dest => assert_eq!(assets.remove(row.id().as_str()), Some(dest), "Missing {row:?}"),
        }
    }
    assert!(assets.is_empty(), "Unknown assets: {assets:?}");
    assert_eq!((ids.len(), commands), (6792, 994));
    println!("Checked {} indexed assets and {commands} tool entries", ids.len() - commands);
}

// Only the build process writes the model bank. Offsets of existing meshes
// stay valid and generated geometry never goes into the source directory.
thread_local! {
    static MODELS: std::cell::RefCell<Vec<u8>> =
        std::cell::RefCell::new(fs::read("native/models.bin").unwrap());
}

fn append_mesh(bytes: &[u8]) -> usize {
    assert!(!bytes.is_empty() && bytes.len() % 2 == 0);
    MODELS.with_borrow_mut(|bank| {
        let offset = bank.len();
        bank.extend_from_slice(bytes);
        offset
    })
}

// Reject a broken model at build time, before it can silently disappear in
// the browser preview or a customer's drawing. Plants use the live generator.
fn verify_additions(root: json::PlanRef<'_>, bank: &[u8], first: usize) {
    let mut seen = HashSet::new();
    let items = root.field(c"items");
    let objects = items.count();
    let styles = root.field(c"styles").count();
    let finishes = root.field(c"materials").count();
    let profiles = root.property(c"trim.profiles").count();
    let plants = items.children().filter(|item| item.has(c"plant")).count();
    // Keep every built-in entry reachable within the bounded browser.
    assert!(objects + styles + finishes <= 16_384, "Library browser capacity exceeded");
    println!("Catalog: {objects} objects ({plants} plants), {styles} styles, {finishes} materials, {profiles} trim profiles");
    let materials: HashSet<_> = root
        .field(c"materials")
        .children()
        .filter_map(|m| m.key())
        .collect();
    for (index, item) in items.children().enumerate() {
        let id = item.id();
        assert!(
            !id.is_empty() && item.key() == Some(id) && seen.insert(id),
            "Invalid or repeated ID {id:?}"
        );
        if index < first {
            continue;
        }
        assert!(
            !item.text(c"name").is_empty() && !item.text(c"category").is_empty(),
            "Missing name or folder for {id:?}"
        );
        for key in [c"width", c"depth", c"height"] {
            let size = item.num(key);
            assert!(size.is_finite() && size > 0., "Invalid {key:?} for {id:?}");
        }
        if item.has(c"plant") {
            continue;
        }
        assert!(
            item.field(c"symbol").count() > 0,
            "Missing symbol for {id:?}"
        );
        if root.property(c"cabinets.types").has(id) && !item.has(c"mesh") {
            continue;
        }
        let mesh = item.field(c"mesh");
        let scale = mesh.num(c"scale");
        assert!(scale.is_finite() && scale > 0., "Invalid scale for {id:?}");
        let n = mesh.num(c"count") as usize;
        let triangles = mesh.num(c"triangles") as usize;
        let offset = mesh.num(c"offset") as usize;
        let slots = mesh.field(c"slots");
        assert!(
            (3..=65536).contains(&n) && (1..=20000).contains(&triangles),
            "Invalid mesh size for {id:?}"
        );
        for name in slots.children().map(|slot| slot.as_text()) {
            let slot = match name.to_bytes() {
                b"flame-glow" => c"flame",
                b"flameCore-glow" => c"flameCore",
                _ => name,
            };
            let material = item.field(c"slots").text(slot);
            assert!(
                materials.contains(material),
                "Missing {material:?} for {id:?} slot {name:?}"
            );
        }
        assert!(
            mesh.has(c"offset") && offset % 2 == 0 && offset + n * 6 + triangles * 8 <= bank.len(),
            "Bad mesh range for {id:?}"
        );
        let start = offset + n * 6;
        for face in bank[start..start + triangles * 8].chunks_exact(8) {
            let value = |i: usize| u16::from_le_bytes([face[i], face[i + 1]]) as usize;
            assert!(
                value(0) < n && value(2) < n && value(4) < n && value(6) < slots.count() as usize,
                "Bad triangle for {id:?}"
            );
        }
    }
}

#[link(name = "cabinet")]
extern "system" {
    fn CreateCompressor(algorithm: u32, alloc: *const c_void, handle: *mut *mut c_void) -> i32;
    fn Compress(
        handle: *mut c_void,
        src: *const u8,
        size: usize,
        dst: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
    fn CloseCompressor(handle: *mut c_void) -> i32;
}

struct Compressor(*mut c_void);
impl Compressor {
    fn new() -> Self {
        let mut handle = null_mut();
        // Windows XPRESS_HUFF, buffer mode. No third party runtime.
        assert_ne!(unsafe { CreateCompressor(4, null(), &mut handle) }, 0);
        Self(handle)
    }

    fn append(&self, out: &mut Vec<u8>, data: &[u8]) {
        let start = out.len();
        let mut len = 0;
        out.reserve(data.len() * 2 + 4096);
        unsafe {
            assert_ne!(
                Compress(
                    self.0,
                    data.as_ptr(),
                    data.len(),
                    out.as_mut_ptr().add(start),
                    out.capacity() - start,
                    &mut len
                ),
                0
            );
            out.set_len(start + len);
        }
    }
}
impl Drop for Compressor {
    fn drop(&mut self) {
        unsafe {
            CloseCompressor(self.0);
        }
    }
}

fn word(buf: &mut Vec<u8>, value: usize) {
    buf.extend_from_slice(&u32::try_from(value).unwrap().to_le_bytes());
}

unsafe fn parse_file(path: &str) -> *mut Json {
    let raw = fs::read(path).unwrap();
    let root = json::parse(raw.as_ptr() as *mut i8, raw.len());
    assert!(!root.is_null(), "Invalid catalog in {path}");
    root
}

unsafe fn children<'a>(value: *mut Json) -> &'a [*mut Json] {
    if value.is_null() || (*value).n == 0 {
        return &[];
    }
    std::slice::from_raw_parts((*value).child, (*value).n as usize)
}

unsafe fn field(value: *mut Json, key: &CStr) -> *mut Json {
    let entry = json::get(value, key.as_ptr().cast_mut());
    assert!(!entry.is_null(), "Missing catalog field {key:?}");
    entry
}

unsafe fn string_field<'a>(value: *mut Json, key: &CStr) -> &'a CStr {
    let entry = field(value, key);
    assert_eq!((*entry).kind, STRING, "Expected text in {key:?}");
    CStr::from_ptr((*entry).value)
}

// Keep the original 365 definitions first. This order is reflected in menus,
// saved IDs and browser lists. Check every offset while producing the index.
unsafe fn merge(pack: &Compressor, out: &Path) -> *mut Json {
    let root = parse_file("native/library.json");
    let stock = parse_file("native/stock.json");
    let base = field(root, c"items");
    let items = field(stock, c"items");
    let sources = field(stock, c"collections");
    for group in [base, items, sources] {
        assert!((*group).kind == OBJECT && (*group).n > 0);
    }
    let mut ids = HashSet::new();
    for &item in children(base) {
        assert!(ids.insert(CStr::from_ptr((*item).key)));
    }
    let bank = fs::read("native/stock.bin").unwrap();
    let count = children(items).len();
    let mut index = Vec::new();
    word(&mut index, bank.len());
    word(&mut index, count);
    let mut frames = Vec::new();
    let mut start = 0;
    for i in 0..count {
        let slot = (*items).child.add(i);
        let item = *slot;
        let id = CStr::from_ptr((*item).key);
        assert!(ids.insert(id) && id == string_field(item, c"id"));
        field(sources, string_field(item, c"collection"));
        let mesh = field(item, c"mesh");
        let n = (*field(mesh, c"count")).number as usize;
        let faces = (*field(mesh, c"triangles")).number as usize;
        assert!((3..=65536).contains(&n) && (1..=20000).contains(&faces));
        assert_eq!((*field(mesh, c"stockOffset")).number, start as f64);
        let end = start + n * 6 + faces * 8;
        word(&mut index, start);
        word(&mut index, frames.len());
        pack.append(&mut frames, &bank[start..end]);
        start = end;
        *slot = null_mut();
        assert_eq!(json::push(base, item), item);
    }
    assert_eq!(start, bank.len());
    word(&mut index, start);
    word(&mut index, frames.len());
    index.extend_from_slice(&frames);
    fs::write(out.join("stock.pack"), index).unwrap();
    json::put(
        root,
        c"collections".as_ptr().cast_mut(),
        json::copy(sources),
    );
    json::drop(stock);
    let mut catalog = json::PlanEdit::from_raw(root);
    let first = catalog.view().field(c"items").count() as usize;
    finishes::extend(catalog.reborrow());
    casework::extend(catalog.reborrow());
    assemblies::extend(catalog.reborrow());
    components::extend(catalog.reborrow());
    landscaping::extend(catalog.reborrow());
    x_finishes::extend(catalog.reborrow());
    assemblies::extend_inventory(catalog.reborrow());
    x_openings::extend(catalog.reborrow());
    x_cabinets::extend(catalog.reborrow());
    x_plants::extend(catalog.reborrow());
    x_trim::extend(catalog.reborrow());
    verify_inventory(catalog.view());
    MODELS.with_borrow(|bank| {
        verify_additions(catalog.view(), bank, first);
        fs::write(out.join("catalog-models.bin"), bank).unwrap();
    });
    root
}

// Every 8-byte record is a key offset and a tagged payload. The payload is
// a child count, a boolean or a string offset. Keep an f64 immediately before
// each number's source string to avoid reparsing coordinates during startup.
unsafe fn compile(pack: &Compressor, out: &Path, root: *mut Json) {
    let mut queue = vec![root];
    let mut records = Vec::new();
    let mut pool = vec![0u8];
    let mut offsets = HashMap::new();
    let mut index_entries = 0;
    let mut intern = |ptr: *mut i8, number: Option<f64>, label: bool| {
        let text = CStr::from_ptr(ptr);
        *offsets.entry((text, number.is_some(), label)).or_insert_with(|| {
            if let Some(value) = number {
                pool.extend_from_slice(&value.to_le_bytes());
            }
            let start = pool.len();
            if label {
                pool.extend_from_slice(inventory::display(text.to_str().unwrap()).as_bytes());
                pool.push(0);
            } else {
                pool.extend_from_slice(text.to_bytes_with_nul());
            }
            start
        })
    };
    let mut i = 0;
    while i < queue.len() {
        let j = &*queue[i];
        let key = if j.key.is_null() {
            0
        } else {
            intern(j.key, None, false)
        };
        let value = match j.kind {
            OBJECT | ARRAY => {
                if i != 0 && j.kind == OBJECT && j.n >= 32 {
                    index_entries += j.n as usize;
                }
                queue.extend_from_slice(children(queue[i]));
                j.n as usize
            }
            NUMBER => intern(j.value, Some(j.number), false),
            STRING => {
                let label = j.key.is_null() || matches!(
                    CStr::from_ptr(j.key).to_bytes(),
                    b"name" | b"label" | b"category" | b"note" | b"description" | b"folder" | b"path"
                );
                intern(j.value, None, label)
            }
            J_BOOL => (j.number != 0.0) as usize,
            NIL => 0,
            _ => unreachable!(),
        };
        word(&mut records, key);
        word(&mut records, (value << 3) | j.kind as usize);
        i += 1;
    }
    let mut catalog = Vec::new();
    assert!(
        queue.len() <= 1_000_000 && pool.len() <= 32 * 1024 * 1024,
        "Catalog exceeds loader limits ({} nodes, {} string bytes)",
        queue.len(),
        pool.len()
    );
    word(&mut catalog, queue.len());
    word(&mut catalog, index_entries);
    word(&mut catalog, pool.len());
    records.extend_from_slice(&pool);
    pack.append(&mut catalog, &records);
    fs::write(out.join("catalog.pack"), catalog).unwrap();
}

pub fn build(out: &Path) {
    for input in [
        "resources.rc",
        "dialogs",
        "HomeCraft.ico",
        "library.json",
        "stock.json",
        "models.bin",
        "stock.bin",
        "x18.tsv",
        "icons.svg",
    ] {
        println!("cargo:rerun-if-changed=native/{input}");
    }
    println!("cargo:rerun-if-changed=src/json.rs");
    println!("cargo:rerun-if-changed=src/inventory.rs");
    println!("cargo:rerun-if-changed=tools/resources.rs");
    for module in [
        "assemblies",
        "casework",
        "components",
        "finishes",
        "landscaping",
        "x_building", "x_cabinets", "x_electrical", "x_finishes", "x_fixtures",
        "x_furniture", "x_groups", "x_openings", "x_parts", "x_plants", "x_trim",
    ] {
        println!("cargo:rerun-if-changed=tools/{module}.rs");
    }
    println!("cargo:rerun-if-env-changed=RC");
    let pack = Compressor::new();
    unsafe {
        let root = merge(&pack, out);
        compile(&pack, out, root);
        json::drop(root);
    }
    let rc = env::var_os("RC").unwrap_or_else(|| "rc.exe".into());
    let status = Command::new(rc)
        .args(["/nologo", "/I", "native", "/I"])
        .arg(out)
        .arg("/fo")
        .arg(out.join("resources.res"))
        .arg("native/resources.rc")
        .status()
        .expect("Windows SDK resource compiler (rc.exe) is required");
    assert!(status.success(), "Windows resource compilation failed");
}
