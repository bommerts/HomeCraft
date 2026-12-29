//! Embedded catalogs, drawing files and desktop exports.
use crate::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{c_void, CStr};
use std::mem::size_of;
use std::ptr::{addr_of, null_mut};
use std::rc::Rc;
use std::slice;

const MESH_LIMIT: usize = 1_048_576;

#[link(name = "cabinet")]
extern "system" {
    fn CreateDecompressor(algorithm: u32, alloc: *const c_void, handle: *mut *mut c_void) -> i32;
    fn Decompress(
        handle: *mut c_void,
        src: *const u8,
        size: usize,
        dst: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
    fn CloseDecompressor(handle: *mut c_void) -> i32;
}

fn resource(id: usize) -> Option<&'static [u8]> {
    // SAFETY: a resource ID stands in for its name pointer. The main module
    // stays mapped and read-only for the lifetime of the process, and Windows
    // reports the exact size of the block which LockResource returns.
    unsafe {
        let entry = FindResourceW(null_mut(), id as *mut u16, 10 as *mut u16);
        if entry.is_null() {
            return None;
        }
        let len = SizeofResource(null_mut(), entry) as usize;
        let data = LockResource(LoadResource(null_mut(), entry)).cast::<u8>();
        (!data.is_null() && len != 0).then(|| slice::from_raw_parts(data, len))
    }
}

struct Decompressor(*mut c_void);

impl Decompressor {
    fn new() -> Option<Self> {
        let mut handle = null_mut();
        // SAFETY: the handle is written only when the call succeeds.
        let ok = unsafe { CreateDecompressor(4, std::ptr::null(), &mut handle) };
        (ok != 0).then_some(Self(handle))
    }
}

impl Drop for Decompressor {
    fn drop(&mut self) {
        // SAFETY: this value owns the handle.
        unsafe { CloseDecompressor(self.0) };
    }
}

// Succeeds only when the frame fills the output exactly.
fn unpack(frame: &[u8], output: &mut [u8]) -> bool {
    let Some(codec) = Decompressor::new() else {
        return false;
    };
    let mut bytes = 0;
    // SAFETY: both lengths come from the slices which own the memory.
    let ok = unsafe {
        Decompress(
            codec.0,
            frame.as_ptr(),
            frame.len(),
            output.as_mut_ptr(),
            output.len(),
            &mut bytes,
        )
    };
    ok != 0 && bytes == output.len()
}

fn word(data: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(offset..offset + 4)?.try_into().ok()?) as usize)
}

// The json module frees a whole catalog through its root pointer, so every
// node, link and string shares a single zeroed block from the Windows CRT.
struct Arena(*mut u8);

impl Arena {
    fn new(bytes: usize) -> Option<Self> {
        // SAFETY: calloc has no preconditions.
        let base = unsafe { calloc(1, bytes) }.cast::<u8>();
        (!base.is_null()).then_some(Self(base))
    }
}

impl Drop for Arena {
    fn drop(&mut self) {
        // SAFETY: the block came from calloc and has not been handed out.
        unsafe { free(self.0.cast()) };
    }
}

// Final addresses inside the arena. These are only computed here. Bounds are
// checked against the matching slice before an address is stored in a node.
struct Layout {
    root: *mut Json,
    links: *mut *mut Json,
    pool: *mut i8,
}

// tools/resources.rs emits one record for each immutable Json node. The
// records decompress directly into spare space in the child pointer array.
// Once every record has been read we reuse that space for the pointers.
// Regular plans and copies of templates remain independently editable.
fn populate(
    at: &Layout,
    nodes: &mut [Json],
    slots: usize,
    records: &[u8],
    pool: &[u8],
) -> Option<()> {
    // With a trailing NUL, every offset within the pool starts a C string.
    if pool.last() != Some(&0) {
        return None;
    }
    let string = |offset: usize| (offset < pool.len()).then(|| at.pool.wrapping_add(offset));
    let count = nodes.len();
    let mut cursor = 1;
    let mut used = 0;
    for (i, (item, record)) in nodes.iter_mut().zip(records.chunks_exact(8)).enumerate() {
        let key = word(record, 0)?;
        if key != 0 {
            item.key = string(key)?;
        }
        let tag = word(record, 4)?;
        let value = tag >> 3;
        item.cap = -2;
        item.kind = (tag & 7) as i32;
        match item.kind {
            ARRAY | OBJECT => {
                item.child = at.links.wrapping_add(used);
                item.n = value as i32;
                if i != 0 && item.kind == OBJECT && value >= 32 {
                    item.cap = -1; // Sorted index follows the ordinary child array.
                    used += value;
                }
                used += value;
                cursor += value;
                if used > slots || cursor > count {
                    return None;
                }
            }
            NUMBER => {
                let bits = pool.get(value.checked_sub(8)?..value)?;
                item.number = f64::from_le_bytes(bits.try_into().ok()?);
                item.value = string(value)?;
            }
            STRING => item.value = string(value)?,
            J_BOOL => item.number = value as f64,
            NIL => {}
            _ => return None,
        }
    }
    (used + 1 == slots && cursor == count && nodes[0].kind == OBJECT).then_some(())
}

// Child lists are laid out in node order, just as populate assigned them.
fn connect(at: &Layout, nodes: &[Json], links: &mut [*mut Json], pool: &[u8]) -> Option<()> {
    let name = |child: *mut Json| -> &[u8] {
        let index = (child as usize - at.root as usize) / size_of::<Json>();
        let offset = nodes[index].key as usize - at.pool as usize;
        CStr::from_bytes_until_nul(&pool[offset..]).map_or(&[], CStr::to_bytes)
    };
    let mut cursor = 1;
    let mut used = 0;
    for item in nodes {
        let n = item.n as usize;
        let group = nodes.get(cursor..cursor + n)?;
        if item.kind == OBJECT && group.iter().any(|child| child.key.is_null()) {
            return None;
        }
        let children = links.get_mut(used..used + n)?;
        for (i, child) in children.iter_mut().enumerate() {
            *child = at.root.wrapping_add(cursor + i);
        }
        if item.cap == -1 {
            links.copy_within(used..used + n, used + n);
            used += n;
            links[used..used + n].sort_unstable_by_key(|&child| name(child));
        }
        used += n;
        cursor += n;
    }
    Some(())
}

// `fill` writes all records, then the string pool, to the slice it receives.
fn assemble(
    count: usize,
    extra: usize,
    chars: usize,
    fill: impl FnOnce(&mut [u8]) -> bool,
) -> Option<*mut Json> {
    if count == 0 || count > 1_000_000 || extra > count || chars > 32 * 1024 * 1024 {
        return None;
    }
    let slots = count + extra;
    let heads = count * size_of::<Json>();
    let table = slots * size_of::<*mut Json>();
    let arena = Arena::new(heads + table + chars)?;
    let at = Layout {
        root: arena.0.cast(),
        links: arena.0.wrapping_add(heads).cast(),
        pool: arena.0.wrapping_add(heads + table).cast(),
    };
    // SAFETY: nodes, links and text split the block without overlapping. The
    // CRT aligns it for pointers. Zeroes and every other bit pattern are valid
    // nodes, pointers and bytes. No slice outlives this function, while stored
    // addresses derive from the block itself and remain valid afterwards.
    unsafe {
        let nodes = slice::from_raw_parts_mut(at.root, count);
        {
            let tail = slice::from_raw_parts_mut(arena.0.add(heads), table + chars);
            let body = &mut tail[table - 8 * count..];
            if !fill(body) {
                return None;
            }
            let (records, pool) = body.split_at(8 * count);
            populate(&at, nodes, slots, records, pool)?;
        }
        let links = slice::from_raw_parts_mut(at.links, slots);
        let pool = slice::from_raw_parts(at.pool.cast::<u8>(), chars);
        connect(&at, nodes, links, pool)?;
        // The JSON destructor recognizes this marker only at an arena root.
        nodes[0].cap = i32::MIN;
    }
    std::mem::forget(arena);
    Some(at.root)
}

fn catalog(data: &[u8]) -> Option<*mut Json> {
    assemble(word(data, 0)?, word(data, 4)?, word(data, 8)?, |body| {
        unpack(&data[12..], body)
    })
}

/// Add the schedules defined in code. The packed rows cannot grow, so their
/// array moves to an ordinary one that lives as long as the process does.
///
/// SAFETY: root must be a catalog from `assemble` that nothing else reads.
unsafe fn extend_schedules(root: *mut Json) {
    let list = unsafe { PlanRef::from_raw(root) }.field(c"schedules");
    let Some(mut rows) = list.duplicate().filter(|r| r.view().kind() == ARRAY) else {
        return;
    };
    crate::construction::add_definitions(rows.edit());
    let source = rows.into_raw();
    let target = list.as_ptr().cast_mut();
    // SAFETY: both nodes are live arrays and the catalog node keeps its key
    // and its read-only mark. The new rows are never released.
    unsafe {
        (*target).child = (*source).child;
        (*target).n = (*source).n;
    }
}

// SAFETY: root must be an unreleased catalog returned by `assemble`.
pub(crate) unsafe fn drop_catalog(root: *mut Json) {
    free(root.cast());
}

fn library() -> Option<Library> {
    let base = resource(102)?;
    let stock = resource(105)?;
    let stock_bytes = word(stock, 0)?;
    let frames = word(stock, 4)?;
    if frames == 0
        || word(stock, 8 + frames * 8)? != stock_bytes
        || word(stock, 12 + frames * 8)? + 16 + frames * 8 != stock.len()
    {
        return None;
    }
    let data = catalog(resource(101)?)?;
    // SAFETY: the new catalog has no other users yet.
    unsafe { extend_schedules(data) };
    Some(Library {
        data,
        models: base.as_ptr().cast_mut(),
        bytes: base.len(),
        stock: stock.as_ptr().cast_mut(),
        stock_bytes,
    })
}

#[no_mangle]
pub extern "C" fn embedded_library() -> Library {
    library().unwrap_or_default()
}

// A render can invoke callbacks which load another object. Rc keeps an active
// mesh alive even when recursive rendering evicts it from the per-thread cache.
thread_local! {
    static CACHE: RefCell<VecDeque<(usize, Rc<[i16]>)>> = const { RefCell::new(VecDeque::new()) };
}

// Each frame is keyed by its offset in the original, uncompressed bank.
fn stock_mesh(data: &[u8], offset: usize, size: usize) -> Option<Rc<[i16]>> {
    let frames = word(data, 4)?;
    let mut lo = 0;
    let mut hi = frames;
    while lo < hi {
        let mid = (lo + hi) / 2;
        if word(data, 8 + mid * 8)? < offset {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let i = 8 + lo * 8;
    if lo == frames
        || word(data, i)? != offset
        || word(data, i + 8)?.checked_sub(offset) != Some(size)
        || size > MESH_LIMIT
        || size % 2 != 0
    {
        return None;
    }
    let packed = data.get(16 + frames * 8..)?;
    let frame = packed.get(word(data, i + 4)?..word(data, i + 12)?)?;
    let mut raw = vec![0; size];
    unpack(frame, &mut raw).then(|| {
        raw.chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect()
    })
}

pub(crate) fn cached_stock_mesh(offset: usize, size: usize) -> Option<Rc<[i16]>> {
    CACHE.with_borrow_mut(|cache| {
        if let Some((_, words)) = cache.iter().find(|(key, _)| *key == offset) {
            return (words.len() * 2 == size).then(|| words.clone());
        }
        let words = stock_mesh(resource(105)?, offset, size)?;
        let mut total = size + cache.iter().map(|(_, v)| v.len() * 2).sum::<usize>();
        while cache.len() >= 64 || total > MESH_LIMIT {
            total -= cache.pop_front()?.1.len() * 2;
        }
        cache.push_back((offset, words.clone()));
        Some(words)
    })
}

// Long path buffers live on the heap. Nested dialogs have a limited stack.
#[no_mangle]
pub unsafe extern "C" fn file_buffer() -> *mut u16 {
    let path = resize(null_mut(), DRAWING_PATH_UNITS * size_of::<u16>()).cast::<u16>();
    path.write(0);
    path
}

// A path buffer owned by this module until it passes to a native caller.
struct PathBuffer(*mut u16);

impl PathBuffer {
    fn new() -> Self {
        // SAFETY: file_buffer has no preconditions and aborts without memory.
        Self(unsafe { file_buffer() })
    }

    fn into_raw(self) -> *mut u16 {
        std::mem::ManuallyDrop::new(self).0
    }
}

impl Drop for PathBuffer {
    fn drop(&mut self) {
        // SAFETY: every buffer here comes from file_buffer.
        unsafe { free(self.0.cast()) };
    }
}

// Borrow native text without its terminator. Null is the empty string.
// SAFETY: s must be null or NUL-terminated, and unchanged during 'a.
pub(crate) unsafe fn wide_units<'a>(s: *const u16) -> &'a [u16] {
    if s.is_null() {
        &[]
    } else {
        slice::from_raw_parts(s, wcslen(s.cast_mut()))
    }
}

// Copy text and its terminator, or leave an empty string if it cannot fit.
// The buffer may not be initialized, so it never becomes a slice.
// SAFETY: out must be writable for `capacity` units (at least one), and must
// not overlap the text.
pub(crate) unsafe fn put_wide(out: *mut u16, capacity: usize, text: &[u16]) -> bool {
    let fits = text.len() < capacity;
    let n = if fits { text.len() } else { 0 };
    std::ptr::copy_nonoverlapping(text.as_ptr(), out, n);
    out.add(n).write(0);
    fits
}

pub(crate) fn path_leaf(path: &[u16]) -> &[u16] {
    path.rsplit(|&c| c == 47 || c == 92)
        .next()
        .unwrap_or_default()
}

fn same_ascii(s: &[u16], name: &str) -> bool {
    s.len() == name.len()
        && s.iter()
            .zip(name.bytes())
            .all(|(&a, b)| a < 128 && (a as u8).eq_ignore_ascii_case(&b))
}

fn reserved_name(name: &[u16]) -> bool {
    let mut base = name.split(|&c| c == 46).next().unwrap_or_default();
    while let [rest @ .., 32] = base {
        base = rest;
    }
    if let [device @ .., 48..=57 | 0xb9 | 0xb2 | 0xb3] = base {
        if same_ascii(device, "com") || same_ascii(device, "lpt") {
            return true;
        }
    }
    ["con", "nul", "aux", "prn", "conin$", "conout$"]
        .iter()
        .any(|key| same_ascii(base, key))
}

// The picker appends extensions only to names without one. Never write
// an export over a plan chosen with a different extension.
fn matches_format(name: &[u16], expected: &[u16]) -> bool {
    if expected.is_empty() || name.contains(&58) || reserved_name(name) {
        return false;
    }
    let Some(dot) = name.iter().rposition(|&ch| ch == 46).filter(|&i| i > 0) else {
        return false;
    };
    let suffix = &name[dot + 1..];
    same_ascii(suffix, &String::from_utf16_lossy(expected))
        || same_ascii(expected, "jpg") && same_ascii(suffix, "jpeg")
        || same_ascii(expected, "html") && same_ascii(suffix, "htm")
}

fn wide_z(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn show_message(text: &str) {
    let mut text = wide_z(text);
    // SAFETY: the text is terminated and lives until the message closes.
    unsafe { notice(text.as_mut_ptr()) };
}

/// The common dialog receives an initialized, full-size buffer. Take a
/// fresh bounded copy of the result before releasing the dialog storage.
///
/// # Safety
/// Call on the initialized desktop thread. The host's native_file must
/// obey its ABI and retain no pointers after the modal dialog returns.
pub unsafe fn choose_drawing(command: i32, current: &DrawingPath) -> Option<DrawingPath> {
    let (save, ext, filter) = match command {
        SAVE_PLAN | SAVE_AS => (true, "house", "HomeCraft Plan (*.house)\0*.house\0JSON (*.json)\0*.json\0"),
        OPEN_PLAN => (false, "house", "House plans (*.house, *.plan, *.caproj, *.json)\0*.house;*.plan;*.caproj;*.json\0HomeCraft Plan (*.house)\0*.house\0Binary plan or project (*.plan, *.caproj)\0*.plan;*.caproj\0JSON (*.json)\0*.json\0"),
        BINARY_PLAN_OPEN => (false, "plan", "Binary plan or project (*.plan, *.caproj)\0*.plan;*.caproj\0"),
        IFC_OPEN => (false, "ifc", "IFC building (*.ifc)\0*.ifc\0"),
        DXF_OPEN => (false, "dxf", "AutoCAD drawings (*.dxf, *.dwg)\0*.dxf;*.dwg\0"),
        _ => return None,
    };
    let suggested = if save && current.is_empty() {
        "My House.house".encode_utf16().collect()
    } else if save {
        current.units().to_vec()
    } else {
        Vec::new()
    };
    choose_file(&suggested, save, ext, filter)
}

/// # Safety
/// Call on the initialized desktop thread. The host must not retain the
/// buffers after its synchronous file dialog. The filter contains pairs
/// of terminated descriptions and patterns, plus one final NUL added here.
pub(crate) unsafe fn choose_file(
    suggested: &[u16],
    save: bool,
    ext: &str,
    filter: &str,
) -> Option<DrawingPath> {
    let fields = filter.strip_suffix('\0')?;
    if fields.split('\0').any(str::is_empty)
        || fields.split('\0').count() % 2 != 0
        || ext.contains('\0')
        || suggested.len() >= DRAWING_PATH_UNITS
        || suggested.contains(&0)
    {
        return None;
    }
    let mut ext = wide_z(ext);
    let mut filter = wide_z(filter);
    let mut file = vec![0; DRAWING_PATH_UNITS];
    file[..suggested.len()].copy_from_slice(suggested);
    let _dialog = EditorGuard::enter();
    // Opening pictures and backdrops accepts several extensions. An
    // omitted default passes a null pointer to the common dialog.
    let default_extension = if ext.len() == 1 {
        null_mut()
    } else {
        ext.as_mut_ptr()
    };
    if !native_file(
        file.as_mut_ptr(),
        save,
        default_extension,
        filter.as_mut_ptr(),
    ) {
        return None;
    }
    let n = file.iter().position(|&unit| unit == 0)?;
    let path = DrawingPath::new(&file[..n])?;
    if path.is_empty() || save && !check_format(path.units(), &ext[..ext.len() - 1]) {
        return None;
    }
    Some(path)
}

/// The file window reads this to allow choosing several files.
pub static CHOOSE_SEVERAL: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
const CHOSEN_FILES: usize = 100;

/// Several files come back as their folder and then each name, separated
/// by nulls. A single file comes back as one full path.
fn chosen_files(list: &[u16]) -> Vec<DrawingPath> {
    let mut parts = list.split(|&unit| unit == 0).take_while(|p| !p.is_empty());
    let Some(first) = parts.next() else {
        return vec![];
    };
    let names: Vec<_> = parts.take(CHOSEN_FILES).collect();
    if names.is_empty() {
        return DrawingPath::new(first).into_iter().collect();
    }
    let slash = u16::from(b'\\');
    let folder = first.strip_suffix(&[slash]).unwrap_or(first);
    names
        .into_iter()
        .filter_map(|name| DrawingPath::new(&[folder, &[slash][..], name].concat()))
        .collect()
}

/// # Safety
/// The same as choose_file, but to open one or more files.
pub(crate) unsafe fn choose_files(ext: &str, filter: &str) -> Vec<DrawingPath> {
    use std::sync::atomic::Ordering::Relaxed;
    let mut ext = wide_z(ext);
    let mut filter = wide_z(filter);
    let mut list = vec![0; DRAWING_PATH_UNITS];
    let _dialog = EditorGuard::enter();
    CHOOSE_SEVERAL.store(true, Relaxed);
    let chosen = native_file(
        list.as_mut_ptr(),
        false,
        ext.as_mut_ptr(),
        filter.as_mut_ptr(),
    );
    CHOOSE_SEVERAL.store(false, Relaxed);
    if chosen {
        chosen_files(&list)
    } else {
        vec![]
    }
}

#[test]
fn chosen_files_come_as_one_path_or_a_folder_and_names() {
    let read = |text: &str| -> Vec<String> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let paths = chosen_files(&units);
        paths.iter().map(|p| String::from_utf16_lossy(p.units())).collect()
    };
    assert_eq!(read("C:\\a\\one.pdf\0\0"), ["C:\\a\\one.pdf"]);
    let two = ["C:\\a\\one.pdf", "C:\\a\\two.pdf"];
    assert_eq!(read("C:\\a\0one.pdf\0two.pdf\0\0old text"), two);
    assert_eq!(read("C:\\\0one.pdf\0two.pdf\0\0"), ["C:\\one.pdf", "C:\\two.pdf"]);
    assert!(read("\0\0").is_empty());
}

#[no_mangle]
pub unsafe extern "C" fn select_file(
    path: *mut u16,
    save: bool,
    ext: *mut u16,
    filter: *mut u16,
) -> bool {
    if !native_file(path, save, ext, filter) {
        return false;
    }
    if !save {
        return true;
    }
    check_format(wide_units(path), wide_units(ext))
}

fn check_format(path: &[u16], expected: &[u16]) -> bool {
    if matches_format(path_leaf(path), expected) {
        return true;
    }
    if same_ascii(expected, "house") && !crate::archives::target_allowed(path) {
        show_message(
            "Files with the .plan or .caproj extension are import-only. Choose a .house file to save your work.",
        );
    } else {
        show_message(&format!(
            "Use a filename matching the selected format (.{wanted}). The file was left unchanged.",
            wanted = String::from_utf16_lossy(expected)
        ));
    }
    false
}

#[no_mangle]
pub unsafe extern "C" fn select_path(save: bool, ext: *mut u16, filter: *mut u16) -> *mut u16 {
    let path = PathBuffer::new();
    if select_file(path.0, save, ext, filter) {
        path.into_raw()
    } else {
        null_mut()
    }
}

fn title_part(text: &CStr) -> Vec<u16> {
    // Only the first 220 UTF-16 units can appear in a file name.
    let bytes = text.to_bytes();
    String::from_utf8_lossy(&bytes[..bytes.len().min(2048)])
        .encode_utf16()
        .collect()
}

fn invalid(c: u16) -> bool {
    c < 32 || c < 128 && b"\\/:*?\"<>|".contains(&(c as u8))
}

fn trim_end(base: &mut Vec<u16>, limit: usize) {
    base.truncate(limit);
    if matches!(base.last(), Some(0xd800..=0xdbff)) {
        base.pop();
    }
    while matches!(base.last(), Some(32 | 46)) {
        base.pop();
    }
}

pub(crate) fn media_name(title: &CStr, extension: &[u16]) -> Option<DrawingPath> {
    let mut base = title_part(title);
    base.truncate(220);
    if let Some(dot) = base.iter().rposition(|&ch| ch == 46) {
        let ext = &base[dot..];
        if same_ascii(ext, &String::from_utf16_lossy(extension))
            || same_ascii(ext, ".webm")
            || same_ascii(ext, ".mp4")
        {
            base.truncate(dot);
        }
    }
    for ch in &mut base {
        if invalid(*ch) {
            *ch = 45;
        }
    }
    trim_end(&mut base, 220);
    if base.is_empty() {
        base.extend("House walkthrough".encode_utf16());
    }
    if reserved_name(&base) {
        base.insert(0, 95);
    }
    if extension.len() >= DRAWING_PATH_UNITS - base.len() {
        return None;
    }
    base.extend_from_slice(extension);
    DrawingPath::new(&base)
}

/// # Safety
/// The output must have room for a complete native path. Inputs are null
/// or terminated and need only be readable until the suggestion is copied.
#[no_mangle]
pub unsafe extern "C" fn media_filename(name: *mut u16, title: *mut i8, extension: *mut u16) {
    if name.is_null() {
        return;
    }
    let title = if title.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(title) }
    };
    let suggested = media_name(title, unsafe { wide_units(extension) }).unwrap_or_default();
    unsafe {
        put_wide(name, DRAWING_PATH_UNITS, suggested.units());
    }
}

fn filename_part(input: &[u16], limit: usize) -> Vec<u16> {
    let mut out = Vec::with_capacity(limit);
    let mut space = false;
    for &ch in input {
        if out.len() == limit {
            break;
        }
        if ch == 32 || invalid(ch) {
            space = !out.is_empty();
            continue;
        }
        if space && out.len() + 1 < limit {
            out.push(32);
        }
        space = false;
        out.push(ch);
    }
    trim_end(&mut out, limit);
    out
}

pub(crate) fn export_name(
    current: &DrawingPath,
    title: &CStr,
    suffix: &CStr,
    extension: &[u16],
) -> Option<DrawingPath> {
    let mut base = filename_part(&title_part(title), 220);
    if base.is_empty() {
        let file = path_leaf(current.units());
        let dot = file
            .iter()
            .rposition(|&ch| ch == 46)
            .filter(|&i| i + 1 < file.len())
            .unwrap_or(file.len());
        base = filename_part(&file[..dot], 220);
    }
    if base.is_empty() {
        base.extend("My House".encode_utf16());
    }
    let part = filename_part(&title_part(suffix), 154);
    if !part.is_empty() {
        if base.len() + 3 + part.len() > 220 {
            base = filename_part(&base, 217 - part.len());
        }
        base.extend(" - ".encode_utf16());
        base.extend_from_slice(&part);
    }
    if reserved_name(&base) {
        base.insert(0, 95);
    }
    if extension.len() >= DRAWING_PATH_UNITS - base.len() {
        return None;
    }
    base.extend_from_slice(extension);
    DrawingPath::new(&base)
}

/// # Safety
/// Name must hold DRAWING_PATH_UNITS writable units. Inputs may be null
/// or terminated strings, borrowed until the suggestion has been copied.
#[no_mangle]
pub unsafe extern "C" fn export_filename(
    name: *mut u16,
    title: *mut i8,
    suffix: *mut i8,
    extension: *mut u16,
) {
    if name.is_null() {
        return;
    }
    let title = if title.is_null() {
        c""
    } else {
        CStr::from_ptr(title)
    };
    let suffix = if suffix.is_null() {
        c""
    } else {
        CStr::from_ptr(suffix)
    };
    let current = DrawingPath::current(&app());
    let result = export_name(&current, title, suffix, wide_units(extension)).unwrap_or_default();
    put_wide(name, DRAWING_PATH_UNITS, result.units());
}

/// Read from the same handle used for the size check. Smaller callers
/// can enforce their own budget before allocating the file buffer.
pub(crate) fn read_bounded_file(path: &[u16], limit: usize) -> Option<Vec<u8>> {
    use std::{ffi::OsString, io::Read, os::windows::ffi::OsStringExt};
    let mut file = std::fs::File::open(OsString::from_wide(path)).ok()?;
    let size = usize::try_from(file.metadata().ok()?.len()).ok()?;
    if size == 0 || size > limit.min(32 * 1024 * 1024) {
        return None;
    }
    let mut buf = vec![0u8; size];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

pub(crate) fn read_bounded_json(path: &[u16], limit: usize) -> Option<json::Owned> {
    json::Owned::from_bytes(&read_bounded_file(path, limit)?)
}

pub(crate) fn read_json_file(path: &[u16]) -> Option<json::Owned> {
    read_bounded_json(path, 32 * 1024 * 1024)
}

/// # Safety
/// The caller lends a terminated Windows path and owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn read_plan(path: *mut u16) -> *mut Json {
    read_json_file(unsafe { wide_units(path) }).map_or(null_mut(), json::Owned::into_raw)
}

/// A Windows prompt can run more editor code before returning. Keep
/// identities and a content stamp only, including edits outside undo history.
pub(crate) struct DocumentMark {
    drawing: DrawingMark,
    history: HistoryPosition,
    path: DrawingPath,
    saved: u64,
    stamp: u64,
}

impl DocumentMark {
    /// # Safety
    /// The editor owns a live drawing and its current history.
    pub(crate) unsafe fn capture() -> Option<Self> {
        let drawing = DrawingMark::capture()?;
        let doc = app().doc.get();
        Some(Self {
            drawing,
            history: HistoryPosition::read(&doc)?,
            path: DrawingPath::current(&app()),
            saved: doc.saved,
            stamp: unsafe { PlanRef::from_raw(doc.plan) }.stamp(0),
        })
    }

    /// # Safety
    /// The current document must be readable. Never follow the old root.
    unsafe fn same_contents(&self) -> bool {
        self.drawing.current()
            && self.history.active()
            && unsafe { PlanRef::from_raw(app().doc.get().plan) }.stamp(0) == self.stamp
    }

    /// # Safety
    /// The current document must be readable after returning from the host.
    pub(crate) unsafe fn current(&self) -> bool {
        (unsafe { self.same_contents() })
            && app().doc.get().saved == self.saved
            && DrawingPath::current(&app()).units() == self.path.units()
    }
}

/// Hold one command across nested dialogs. A save requested by the close
/// prompt uses this same guard. A second independent command cannot enter.
pub(crate) struct FileAction {
    _busy: EditorGuard,
}

impl FileAction {
    pub(crate) fn begin() -> Option<Self> {
        (on_editor_thread() && !editor_busy()).then(|| Self {
            _busy: EditorGuard::enter(),
        })
    }

    /// # Safety
    /// The desktop and its services must be live until the command returns.
    unsafe fn save(&self, save_as: bool) -> bool {
        let instance = app().doc.get().instance;
        // SAFETY: this is the outer editor command. Finish pending input
        // before borrowing the current history or selecting a destination.
        if !unsafe { finish_measure(true, true) } || app().doc.get().instance != instance {
            return false;
        }
        let Some(before) = (unsafe { DocumentMark::capture() }) else {
            return false;
        };
        let selected;
        let path = if save_as || before.path.is_empty() {
            let Some(path) = (unsafe { choose_drawing(SAVE_AS, &before.path) }) else {
                return false;
            };
            if !unsafe { before.current() } {
                return false;
            }
            selected = path;
            &selected
        } else {
            &before.path
        };
        if !path.allowed_target() {
            unsafe {
                notice(wide_ptr!("Files with the .plan or .caproj extension are import-only. Choose a .house file to save your work."))
            };
            return false;
        }
        // SAFETY: copy the active history slot now. Windows can release or
        // replace the original storage without affecting the bytes on disk.
        let image = unsafe { app().doc.get().committed_drawing() };
        let result = image
            .as_ref()
            .map_or(SAVE_ERROR, |image| save_archive(path, &image.text, None));
        if result == SAVE_ERROR {
            unsafe {
                notice(wide_ptr!(
                    "Unable to save the plan. The existing file was left in place."
                ))
            };
            return false;
        }
        if !unsafe { before.current() } {
            return false;
        }
        path.store(&app());
        app().doc.update(|mut doc| {
            doc.saved = before.history.selected_revision;
            doc
        });
        // SAFETY: all inputs are independent of editor storage. Recheck
        // contents after callbacks before allowing a pending close to continue.
        unsafe {
            remember_drawing(path);
            recovery_close(true);
            update_ui();
        }
        if result == SAVE_NO_ARCHIVE {
            unsafe {
                notice(wide_ptr!("The plan was saved, but Windows could not finish updating its backup. Check the archive folder and available disk space."))
            };
        } else if result == SAVE_ARCHIVE_FULL
            && unsafe { PlanRef::from_raw(app().prefs.get()) }.option(c"autoArchiveWarning", true)
        {
            unsafe {
                notice(wide_ptr!("The plan was saved. Its archive is at the backup limit. New dated copies replace the oldest ones."))
            };
        }
        (unsafe { before.same_contents() })
            && app().doc.get().saved == before.history.selected_revision
            && DrawingPath::current(&app()).units() == path.units()
    }

    /// # Safety
    /// The editor thread owns the live desktop. Finishing tools can create
    /// an undo step, so capture the prompt state only after those changes.
    unsafe fn proceed(&self) -> bool {
        let instance = app().doc.get().instance;
        unsafe {
            finish_cost_edit();
            walker_stop();
            if !finish_measure(true, true) {
                return false;
            }
            preview_stop();
            solar_stop();
            vr_stop();
            walk_stop();
            views_finish();
        }
        let doc = app().doc.get();
        if doc.instance != instance || doc.current_step().is_none() {
            return false;
        }
        if !doc.unsaved() {
            return true;
        }
        let Some(before) = (unsafe { DocumentMark::capture() }) else {
            return false;
        };
        let answer = unsafe {
            native_prompt(
                app().main.get(),
                wide_ptr!("Save changes to the current plan?"),
                wide_ptr!("HomeCraft"),
                3 | 32,
            )
        };
        if !unsafe { before.current() } {
            return false;
        }
        answer == 7 || (answer == 6 && unsafe { self.save(false) })
    }
}

/// # Safety
/// Call from a desktop command with a live drawing on the editor thread.
pub unsafe fn save_drawing(save_as: bool) -> bool {
    FileAction::begin().is_some_and(|action| unsafe { action.save(save_as) })
}

/// # Safety
/// Call from the editor thread before closing or replacing the live desktop.
pub unsafe fn prepare_to_close_drawing() -> bool {
    FileAction::begin().is_some_and(|action| unsafe { action.proceed() })
}

fn first_plan_level(drawing: PlanRef<'_>) -> i32 {
    drawing
        .field(c"levels")
        .children()
        .position(|row| row.is(c"kind", c"floor"))
        .and_then(|i| i32::try_from(i).ok())
        .unwrap_or(0)
}

/// # Safety
/// The starting desktop owns an initialized catalog and an empty document.
pub unsafe fn initial_drawing() -> bool {
    if !on_editor_thread() || app().lib.get().data.is_null() || app().lib.get().models.is_null() {
        return false;
    }
    let load = |drawing| unsafe { load_drawing(app().doc.as_ptr(), drawing) };
    let preferred = unsafe { drawing_from(DrawingSource::Default) };
    if !preferred.is_some_and(load) {
        // Fall back to the unmodified built-in drawing, as at first start.
        let blank = unsafe { PlanRef::from_raw(app().lib.get().data) }
            .field(c"templates")
            .at(0)
            .field(c"plan")
            .duplicate();
        if !blank.is_some_and(load) {
            return false;
        }
    }
    unsafe { preferences_apply() };
    app().recovery_revision.set(u64::MAX);
    app()
        .level
        .set(first_plan_level(unsafe { PlanRef::from_raw(plan()) }));
    true
}

impl FileAction {
    /// # Safety
    /// The editor owns a complete desktop, document and drawing caches.
    /// A detached replacement is consumed on success, rejection or cancel.
    unsafe fn replace(
        &self,
        drawing: Option<json::Owned>,
        path: &DrawingPath,
        recovered: bool,
    ) -> bool {
        let Some(drawing) = drawing else {
            unsafe {
                notice(wide_ptr!(
                    "Could not read this plan. Check the file format and the 32 MB size limit."
                ))
            };
            return false;
        };
        let converted = !path.is_empty() && drawing.view().num(c"version") == 1.;
        let previous = app().doc.get().instance;
        // SAFETY: release interactive tools before the old plan goes away.
        unsafe {
            recording_finish();
            cancel_drag();
        }
        if app().doc.get().instance != previous {
            return false;
        }
        if !unsafe { load_drawing(app().doc.as_ptr(), drawing) } {
            unsafe { notice(wide_ptr!("This file is not a supported HomeCraft plan.")) };
            return false;
        }
        let installed = app().doc.get().instance;
        // Invalidate identities before closing any old window. Its cleanup
        // can ask about the selection or cached room graph synchronously.
        unsafe {
            select_one(null_mut());
            release_editor_faces();
            drop(app().cad_points.take());
        }
        app().picked_owner.set(null_mut());
        app().reference_level.as_array_of_cells()[0].set(0);
        app().zoom_count.set(0);
        app().wheel_tick.set(0);
        path.store(&app());
        app()
            .level
            .set(first_plan_level(unsafe { PlanRef::from_raw(plan()) }));
        if converted || recovered {
            app().doc.update(|mut state| {
                state.saved = u64::MAX;
                state
            });
        }

        // SAFETY: UI services own their resources and can release them only
        // on this thread. No drawing borrows survive any of these calls.
        unsafe { views_init() };
        if app().doc.get().instance != installed {
            return false;
        }
        reset_sheet_selection();
        clear_plan_pictures();
        unsafe {
            clear_camera();
            render_reset();
        }
        dispose_plots();
        unsafe {
            recovery_close(true);
            preferences_apply();
        }
        if !recovered && !path.is_empty() {
            unsafe { remember_drawing(path) }
        }
        if app().doc.get().instance != installed {
            return false;
        }
        unsafe {
            refresh();
            show_view(PLAN_VIEW);
            set_tool(SELECT_TOOL);
        }
        if app().doc.get().instance != installed {
            return false;
        }
        reset_tool_history();
        unsafe {
            fit_plan();
            redraw();
        }
        if converted {
            unsafe {
                SetWindowTextW(
                    app().status.get(),
                    wide_ptr!("Converted an older plan. Save to keep it in the current format."),
                )
            };
        }
        app().doc.get().instance == installed
    }

    /// # Safety
    /// Own the active desktop and a detached input on the editor thread.
    pub(crate) unsafe fn install(
        &self,
        drawing: Option<json::Owned>,
        path: &DrawingPath,
        recovered: bool,
    ) -> bool {
        if drawing.is_some() && !unsafe { self.proceed() } {
            return false;
        }
        unsafe { self.replace(drawing, path, recovered) }
    }
}

/// # Safety
/// Called with a live desktop on the editor thread.
pub(crate) unsafe fn install_drawing(
    drawing: Option<json::Owned>,
    path: &DrawingPath,
    recovered: bool,
) -> bool {
    FileAction::begin().is_some_and(|action| unsafe { action.install(drawing, path, recovered) })
}

/// # Safety
/// The caller transfers a detached drawing and lends a terminated path.
/// The input is consumed even if the path is invalid or a dialog is canceled.
pub unsafe fn receive_drawing(root: *mut Json, path: *const u16, recovered: bool) -> bool {
    if on_editor_thread() && !root.is_null() && root == app().doc.get().plan {
        return false;
    }
    let drawing = unsafe { json::Owned::take_root(root) };
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    unsafe { install_drawing(drawing, &path, recovered) }
}

/// # Safety
/// The editor owns the live desktop, catalog, profiles and current drawing.
pub unsafe fn start_drawing(source: DrawingSource) -> bool {
    let Some(action) = FileAction::begin() else {
        return false;
    };
    let drawing = unsafe { drawing_from(source) };
    unsafe { action.install(drawing, &DrawingPath::default(), false) }
}

impl FileAction {
    /// # Safety
    /// The editor and its in-process import dialogs must be initialized.
    unsafe fn import_building(&self, path: &DrawingPath) -> bool {
        let Some(mark) = (unsafe { DocumentMark::capture() }) else {
            return false;
        };
        let mut summary = [0; 2048];
        let binary_plan = path.has_extension(".plan") || path.has_extension(".caproj");
        let incoming = if path.has_extension(".caproj") {
            let Some(bytes) = (unsafe { crate::binary_plan::project_choice(path) }) else {
                return false;
            };
            if !unsafe { mark.current() } {
                return false;
            }
            unsafe { crate::binary_plan::project_drawing(&bytes, &mut summary) }
        } else if binary_plan {
            unsafe { import_binary_plan(path.units(), &mut summary) }
        } else {
            let _cursor = WaitCursor::enter();
            // SAFETY: the library is live during decoding. The reader owns
            // its plan and all geometry before the cursor is restored.
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let mut skipped = 0;
            import_ifc(library, path.units(), &mut skipped, Some(&mut summary))
        };
        if !unsafe { mark.current() } {
            return false;
        }
        let Some(drawing) = incoming else {
            let message = if binary_plan {
                summary.as_mut_ptr()
            } else {
                wide_ptr!("No supported building geometry found. Use an uncompressed IFC file up to 32 MB.")
            };
            unsafe { notice(message) };
            return false;
        };
        let title = if binary_plan {
            wide_ptr!("Import Binary Plan")
        } else {
            wide_ptr!("Import IFC Building")
        };
        // SAFETY: both UTF-16 strings are terminated and outlive the prompt.
        let answer =
            unsafe { native_prompt(app().main.get(), summary.as_mut_ptr(), title, 1 | 64) };
        if answer != 1 || !unsafe { mark.current() } {
            return false;
        }
        unsafe { self.install(Some(drawing), &DrawingPath::default(), true) }
    }

    /// # Safety
    /// The editor owns the drawing, importer and any converter window.
    unsafe fn import_cad(&self, path: &DrawingPath) -> bool {
        let converter = if path.has_extension(".dwg") {
            let Some(exe) = installed_converter() else {
                unsafe {
                    notice(wide_ptr!("DWG requires ODA File Converter. Install it in Program Files or import an ASCII DXF drawing."))
                };
                return false;
            };
            Some(exe)
        } else {
            None
        };
        let result = unsafe { import_drawing_file(path, converter.as_ref()) };
        match result {
            -1 => unsafe {
                notice(wide_ptr!("Could not read the drawing. Check the file format and the 32 MiB size limit. DXF files must be text files with supported model-space geometry."))
            },
            -2 => unsafe {
                notice(wide_ptr!("Nothing was imported. Check the selected layers, terrain perimeter, units and object count. For large surveys, try a grouped drawing or fewer layers."))
            },
            n if n > 0 => {
                unsafe {
                    changed(true);
                    show_view(PLAN_VIEW);
                    fit_plan();
                }
                return true;
            }
            _ => (),
        }
        false
    }

    /// # Safety
    /// A desktop command owns this action and the current document.
    unsafe fn open(&self, path: &DrawingPath) -> bool {
        if path.is_empty() {
            return false;
        }
        if path.has_extension(".caproj") {
            // Read the choice, then import into files of its own before the
            // open drawing is asked about or replaced.
            match unsafe { crate::project_import::whole_project() } {
                Some(true) => {
                    let Some(plan) = (unsafe { crate::project_import::import_project(path) })
                    else {
                        return false;
                    };
                    return unsafe { self.proceed() }
                        && unsafe { self.replace(read_json_file(plan.units()), &plan, false) };
                }
                Some(false) => {}
                None => return false,
            }
        }
        if path.has_extension(".plan")
            || path.has_extension(".caproj")
            || path.has_extension(".ifc")
        {
            return unsafe { self.import_building(path) };
        }
        if path.has_extension(".dwg") || path.has_extension(".dxf") {
            return unsafe { self.import_cad(path) };
        }
        // Saving the current file may change the exact path being opened.
        // Wait until that decision finishes before reading any bytes.
        if !unsafe { self.proceed() } {
            return false;
        }
        unsafe { self.replace(read_json_file(path.units()), path, false) }
    }
}

/// # Safety
/// Called by a live desktop on its registered thread. The path is owned
/// independently of the editor and can safely name the current drawing.
pub unsafe fn open_path(path: &DrawingPath) -> bool {
    FileAction::begin().is_some_and(|action| unsafe { action.open(path) })
}

/// # Safety
/// Called by the live desktop's open or import command.
pub unsafe fn choose_and_open_drawing(command: i32) -> bool {
    let Some(action) = FileAction::begin() else {
        return false;
    };
    let Some(before) = (unsafe { DocumentMark::capture() }) else {
        return false;
    };
    let Some(path) = (unsafe { choose_drawing(command, &DrawingPath::default()) }) else {
        return false;
    };
    (unsafe { before.current() }) && unsafe { action.open(&path) }
}

// Stage beside the destination, keeping long names within component limits.
// Never truncate an existing stage file, even after an earlier failed save.
fn stage_path(full: &[u16], pid: u32) -> Option<Vec<u16>> {
    let name = path_leaf(full);
    if name.is_empty() || name.contains(&58) || reserved_name(name) || full.len() > 32_730 {
        return None;
    }
    let (prefix, tail) = if (full.len() + 20 >= 260 || name.len() > 235) && name.len() > 29 {
        let hash = name.iter().fold(2166136261u32, |h, &ch| {
            (h ^ ch as u32).wrapping_mul(16777619)
        });
        (
            &full[..full.len() - name.len()],
            format!(".oa-{pid:08x}-{hash:08x}.tmp"),
        )
    } else {
        (full, format!(".{pid}.tmp"))
    };
    Some(prefix.iter().copied().chain(tail.encode_utf16()).collect())
}

pub(crate) fn staged_path(path: &DrawingPath) -> Option<DrawingPath> {
    let temp = stage_path(path.units(), GetCurrentProcessId())?;
    DrawingPath::new(&temp)
}

/// A file created exclusively beside its destination. Only the creator
/// removes its temporary file. A moved stage no longer owns the old name.
struct FileStage<'a> {
    target: &'a DrawingPath,
    path: DrawingPath,
    pending: bool,
}

pub(crate) fn install_file(from: &DrawingPath, to: &DrawingPath, replace: bool) -> bool {
    const WRITE_THROUGH: u32 = 8;
    const REPLACE: u32 = 1;
    let flags = WRITE_THROUGH | if replace { REPLACE } else { 0 };
    // SAFETY: both names are owned, terminated, and read synchronously.
    unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) != 0 }
}

fn discard_file(path: &DrawingPath) {
    // SAFETY: our file's terminated name stays live through deletion.
    unsafe {
        DeleteFileW(path.as_ptr());
    }
}

impl FileStage<'_> {
    fn install(mut self, replace: bool) -> bool {
        if !install_file(&self.path, self.target, replace) {
            return false;
        }
        self.pending = false;
        true
    }

    fn backup_path(&self) -> Option<DrawingPath> {
        let units = self.path.units();
        let stem = units.strip_suffix(&[46, 116, 109, 112])?;
        let name: Vec<_> = stem.iter().copied().chain(".old".encode_utf16()).collect();
        DrawingPath::new(&name)
    }
}

impl Drop for FileStage<'_> {
    fn drop(&mut self) {
        if self.pending {
            discard_file(&self.path);
        }
    }
}

/// A companion must go in first. Preserve any existing material file
/// until its model has been installed, including on early returns.
struct Companion<'a> {
    target: &'a DrawingPath,
    previous: Option<DrawingPath>,
    installed: bool,
}

impl<'a> Companion<'a> {
    fn prepare(stage: &FileStage<'a>, replace: bool) -> Option<Self> {
        let target = stage.target;
        let previous = if replace && target.exists() {
            let backup = stage.backup_path()?;
            const DIRECTORY_OR_READONLY_OR_REPARSE: u32 = 16 | 1 | 1024;
            // SAFETY: GetFileAttributesW reads the owned name only.
            let flags = unsafe { GetFileAttributesW(target.as_ptr()) };
            if flags & DIRECTORY_OR_READONLY_OR_REPARSE != 0
                || !install_file(target, &backup, false)
            {
                return None;
            }
            Some(backup)
        } else {
            None
        };
        Some(Self {
            target,
            previous,
            installed: false,
        })
    }

    fn commit(mut self) {
        self.installed = false;
        if let Some(previous) = self.previous.take() {
            discard_file(&previous);
        }
    }
}

impl Drop for Companion<'_> {
    fn drop(&mut self) {
        if self.installed {
            discard_file(self.target);
        }
        if let Some(previous) = &self.previous {
            // Never overwrite an unrelated file that appeared during rollback.
            // If Windows refuses to restore, leave the backup recoverable.
            install_file(previous, self.target, false);
        }
    }
}

/// This guard closes the stream before the stage can be deleted or moved.
struct StageWriter(Option<std::ptr::NonNull<c_void>>);

impl StageWriter {
    fn close(mut self) -> bool {
        let Some(stream) = self.0.take() else {
            return false;
        };
        // SAFETY: the stream is ours, and this transfers the only close.
        unsafe { close_output(stream.as_ptr(), true) }
    }
}

impl Drop for StageWriter {
    fn drop(&mut self) {
        if let Some(stream) = self.0.take() {
            // SAFETY: an unfinished stream is still owned exclusively here.
            unsafe {
                close_output(stream.as_ptr(), false);
            }
        }
    }
}

/// Field order closes an unfinished stream before dropping its temporary name.
pub(crate) struct StagedFile<'a> {
    writer: StageWriter,
    file: FileStage<'a>,
}

impl<'a> StagedFile<'a> {
    pub(crate) fn create(target: &'a DrawingPath) -> Option<Self> {
        let path = staged_path(target)?;
        // SAFETY: a terminated path and mode, with exclusive creation.
        // A pre-existing stage never comes under this guard's ownership.
        // "N" keeps the handle out of helper processes started meanwhile.
        // One that held it would block the move into place.
        let stream = std::ptr::NonNull::new(unsafe { _wfopen(path.as_ptr(), wide_ptr!("wbxN")) })?;
        Some(Self {
            writer: StageWriter(Some(stream)),
            file: FileStage {
                target,
                path,
                pending: true,
            },
        })
    }

    /// Borrow for a synchronous write. Do not close the stream.
    pub(crate) fn stream(&self) -> *mut c_void {
        self.writer.0.map_or(null_mut(), std::ptr::NonNull::as_ptr)
    }

    pub(crate) fn write_all(self, bytes: &[u8]) -> bool {
        self.write_with(|out| {
            out.bytes(bytes);
            true
        })
    }

    pub(crate) fn write_with(self, write: impl FnOnce(&NativeOutput) -> bool) -> bool {
        // SAFETY: the writer is exclusively borrowed until the closure returns.
        let written = unsafe { NativeOutput::with(self.stream(), |out| write(out) && out.ok()) };
        self.finish(written == Some(true))
    }

    pub(crate) fn finish(self, written: bool) -> bool {
        written && self.writer.close() && self.file.install(true)
    }

    pub(crate) fn finish_pair(self, other: StagedFile<'_>, replace_other: bool) -> bool {
        if !other.writer.close() || !self.writer.close() {
            return false;
        }
        let Some(mut companion) = Companion::prepare(&other.file, replace_other) else {
            return false;
        };
        if !other.file.install(false) {
            return false;
        }
        companion.installed = true;
        if !self.file.install(true) {
            return false;
        }
        companion.commit();
        true
    }
}

#[no_mangle]
pub unsafe extern "C" fn saving_name(path: *mut u16, temp: *mut u16) -> bool {
    !temp.is_null()
        && stage_path(wide_units(path), GetCurrentProcessId())
            .is_some_and(|stage| put_wide(temp, DRAWING_PATH_UNITS, &stage))
}

#[no_mangle]
pub unsafe extern "C" fn saving(path: *mut u16, temp: *mut u16) -> *mut c_void {
    if !saving_name(path, temp) {
        return null_mut();
    }
    _wfopen(temp, wide_ptr!("wbxN"))
}

#[no_mangle]
pub unsafe extern "C" fn begin_output(out: *mut FileOutput, target: *mut u16) -> *mut c_void {
    // Callers may pass an uninitialized record.
    out.write(FileOutput::default());
    let temp = PathBuffer::new();
    let stream = saving(target, temp.0);
    if !stream.is_null() {
        out.write(FileOutput {
            target,
            temp: temp.into_raw(),
            stream,
        });
    }
    stream
}

/// Temporary access to a CRT stream. There is no safe way to construct
/// an output from an arbitrary handle or to close it through a writer.
pub(crate) struct NativeOutput {
    file: std::ptr::NonNull<c_void>,
    failed: std::cell::Cell<bool>,
}

/// A borrowed stream supports ordinary Rust writers without exporting its
/// handle or granting the ability to close it. A short write is terminal.
impl std::io::Write for &NativeOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes(bytes);
        if self.failed.get() {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        // SAFETY: NativeOutput::with keeps the stream open for this borrow.
        if self.failed.get() || unsafe { fflush(self.file.as_ptr()) } != 0 {
            self.failed.set(true);
            return Err(std::io::Error::other("Could not flush output"));
        }
        Ok(())
    }
}

impl NativeOutput {
    /// # Safety
    /// The caller must keep the writable binary FILE open, exclusively
    /// reserved for this writer, until the closure returns.
    pub(crate) unsafe fn with<R>(file: *mut c_void, write: impl FnOnce(&Self) -> R) -> Option<R> {
        let out = Self {
            file: std::ptr::NonNull::new(file)?,
            failed: std::cell::Cell::new(false),
        };
        Some(write(&out))
    }

    pub(crate) fn bytes(&self, bytes: &[u8]) {
        if bytes.is_empty() || self.failed.get() {
            return;
        }
        // SAFETY: fwrite reads the initialized slice synchronously. The
        // enclosing call keeps this FILE live and reserved for output.
        let n = unsafe {
            fwrite(
                bytes.as_ptr().cast_mut().cast(),
                1,
                bytes.len(),
                self.file.as_ptr(),
            )
        };
        if n != bytes.len() {
            self.failed.set(true);
        }
    }

    pub(crate) fn print(&self, args: std::fmt::Arguments<'_>) {
        if !self.failed.get() {
            self.bytes(args.to_string().as_bytes());
        }
    }

    pub(crate) fn ok(&self) -> bool {
        // SAFETY: the same open CRT stream is borrowed throughout.
        !self.failed.get() && unsafe { ferror(self.file.as_ptr()) } == 0
    }

    pub(crate) fn seek(&self, offset: i64) -> bool {
        if offset < 0 || !self.ok() {
            return false;
        }
        // SAFETY: this borrow reserves the stream for the writer. A failed
        // seek prevents later writes from reaching an unintended position.
        if unsafe { _fseeki64(self.file.as_ptr(), offset, 0) } != 0 {
            self.failed.set(true);
            return false;
        }
        true
    }

    pub(crate) fn position(&self) -> Option<i64> {
        // SAFETY: the stream stays open for this entire borrow.
        let pos = unsafe { _ftelli64(self.file.as_ptr()) };
        (pos >= 0 && self.ok()).then_some(pos)
    }
}

#[no_mangle]
pub unsafe extern "C" fn close_output(stream: *mut c_void, written: bool) -> bool {
    let ok = written && ferror(stream) == 0 && fflush(stream) == 0 && _commit(_fileno(stream)) == 0;
    fclose(stream) == 0 && ok
}

#[no_mangle]
pub unsafe extern "C" fn end_output(out: *mut FileOutput, written: bool) -> bool {
    let FileOutput {
        target,
        temp,
        stream,
    } = out.read();
    if stream.is_null() {
        return false;
    }
    out.write(FileOutput::default());
    let temp = PathBuffer(temp);
    const REPLACE_EXISTING: u32 = 1;
    const WRITE_THROUGH: u32 = 8;
    let ok = close_output(stream, written)
        && MoveFileExW(temp.0, target, REPLACE_EXISTING | WRITE_THROUGH) != 0;
    if !ok {
        DeleteFileW(temp.0);
    }
    ok
}

/// # Safety
/// Lend a terminated path and a terminated byte string until the write returns.
#[no_mangle]
pub unsafe extern "C" fn save_bytes(path: *mut u16, text: *mut i8) -> bool {
    if text.is_null() {
        return false;
    }
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let bytes = unsafe { CStr::from_ptr(text) }.to_bytes();
    StagedFile::create(&path).is_some_and(|file| file.write_all(bytes))
}

fn quoted_cell(data: &[u8]) -> Vec<u8> {
    let mut cell = Vec::with_capacity(data.len() + 3);
    cell.push(b'"');
    // Preserve spreadsheet formula escaping, including leading tab or CR.
    // Text that already starts with apostrophes gets one more, so reading
    // the file back removes exactly the one added here.
    let quotes = data.iter().take_while(|&&c| c == b'\'').count();
    if data.get(quotes).is_some_and(|c| b"=+-@\t\r".contains(c)) {
        cell.push(b'\'');
    }
    for &ch in data {
        if ch == b'"' {
            cell.push(b'"');
        }
        cell.push(ch);
    }
    cell.push(b'"');
    cell
}

/// Quote text exactly once. Numeric columns are written separately.
pub(crate) fn csv_text(out: &mut impl std::io::Write, value: &CStr) -> std::io::Result<()> {
    out.write_all(&quoted_cell(value.to_bytes()))
}

/// # Safety
/// The caller lends a writable stream and a terminated field value.
#[no_mangle]
pub unsafe extern "C" fn csv_cell(stream: *mut c_void, value: *mut i8) {
    if value.is_null() {
        return;
    }
    let text = unsafe { CStr::from_ptr(value) };
    // Native callers check the stream on close.
    unsafe {
        NativeOutput::with(stream, |mut output| csv_text(&mut output, text));
    }
}

fn schedule_length(item: PlanRef<'_>) -> f64 {
    let mut len = length(item.direction());
    let mut previous = None;
    for point in item.field(c"pts").children().map(|v| v.xy()) {
        if let Some(a) = previous {
            len += dist(a, point);
        }
        previous = Some(point);
    }
    len
}

fn schedule(
    out: &mut impl std::io::Write,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
) -> std::io::Result<()> {
    out.write_all(b"\xef\xbb\xbfFloor,Category,Item,Width (in),Depth (in),Height (in),Length (ft),Area (sq ft)\r\n")?;
    let tags = drawing.field(c"roomTags");
    let walls = drawing.field(c"walls");
    for floor in drawing.field(c"levels").children() {
        let name = quoted_cell(floor.text(c"name").to_bytes());
        let rooms = DetectedFaces::new(drawing, floor.id());
        for room in rooms.rooms() {
            let tag = tags.resolve_child(room.tag);
            out.write_all(&name)?;
            out.write_all(b",Room,")?;
            csv_text(out, tag.text(c"name"))?;
            write!(out, ",,,,,{:.3}\r\n", room.area / 144.)?;
        }
        for group in [
            c"walls",
            c"openings",
            c"objects",
            c"stairs",
            c"beams",
            c"mepRuns",
        ] {
            for item in drawing.field(group).children() {
                let parent = if group == c"openings" {
                    walls.find_id(item.text(c"wallId"))
                } else {
                    item
                };
                if !parent.is(c"levelId", floor.id()) {
                    continue;
                }
                out.write_all(&name)?;
                out.write_all(b",")?;
                out.write_all(group.to_bytes())?;
                out.write_all(b",")?;
                let label = match group.to_bytes() {
                    b"objects" => catalog_definition(library, item).text(c"name"),
                    b"openings" => catalog_definition(library, item).text(c"label"),
                    _ => item.text(c"kind"),
                };
                csv_text(out, if label.is_empty() { group } else { label })?;
                let len = schedule_length(item);
                let width = item.number(c"width", item.num(c"thickness"));
                let height = item.num(c"height");
                write!(
                    out,
                    ",{},{},{},{:.4},{:.4}\r\n",
                    significant_text(width, 4),
                    significant_text(item.num(c"depth"), 4),
                    significant_text(height, 4),
                    len / 12.,
                    len * height / 144.
                )?;
            }
        }
    }
    Ok(())
}

fn dxf_options(all: bool) -> json::Owned {
    let mut options = json::Owned::empty_object();
    options.edit().set_flag(c"all", all);
    options.edit().set_flag(c"centerlines", true);
    for field in [c"aci", c"fills", c"patterns"] {
        options.edit().set_flag(field, false);
    }
    options
}

/// # Safety
/// Called with a live editor. A save dialog may dispatch nested messages.
#[no_mangle]
pub unsafe extern "C" fn export_file(command: i32) -> bool {
    let (extension, filter) = match command {
        IMAGE_PLAN => return export_plan_image(),
        IMAGE_3D => return render_command(R_EXPORT),
        DXF_FILE | DXF_ALL_FILE | DWG_FILE | DWG_ALL_FILE => return export_drawing(command),
        IFC_FILE => return export_ifc(),
        ESTIMATE_FILE => ("csv", "Materials list (*.csv)\0*.csv\0"),
        PDF_FILE => ("pdf", "Construction sheets (*.pdf)\0*.pdf\0"),
        PNG_FILE => ("png", "Current view (*.png)\0*.png\0"),
        CSV_FILE => ("csv", "Schedule (*.csv)\0*.csv\0"),
        MODEL_EXPORT | OBJ_FILE | GLB_FILE | GLTF_FILE | USDZ_FILE | DAE_FILE | STUDIO_FILE
        | STL_FILE | DXF3D_FILE => return export_model(command),
        _ => return false,
    };
    let Some(before) = (unsafe { DocumentMark::capture() }) else {
        return false;
    };
    let Some(path) = (unsafe { choose_file(&[], true, extension, filter) }) else {
        return true;
    };
    if !unsafe { before.current() } {
        return true;
    }
    unsafe { write_to_target(&path, command) }
}

/// # Safety
/// The native caller supplies a terminated path and a live editor.
/// Copy the path before any renderer or file callback can run.
#[no_mangle]
pub unsafe extern "C" fn write_export(path: *mut u16, command: i32) -> bool {
    let Some(target) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    unsafe { write_to_target(&target, command) }
}

/// # Safety
/// Run on the editor thread. The native exporters borrow the drawing
/// and the open stage synchronously, without closing the file.
unsafe fn write_to_target(target: &DrawingPath, command: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    if let Some(mut model) = model_defaults(command) {
        model.edit().set_flag(c"zip", false);
        return unsafe { export_scene_file(target, model.view()) };
    }
    let Some(out) = StagedFile::create(target) else {
        return false;
    };
    if command == CSV_FILE {
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        return out.write_with(|mut file| schedule(&mut file, library, drawing).is_ok());
    }
    if command == ESTIMATE_FILE {
        return out.write_with(|file| unsafe { export_estimate(file) });
    }
    if command == PDF_FILE {
        return out.write_with(|file| unsafe { drawing_pdf(file) });
    }
    let stream = out.stream();
    let written = match command {
        PNG_FILE => unsafe { write_current_png(stream) },
        IFC_FILE => unsafe { write_ifc(stream) },
        DXF_FILE | DXF_ALL_FILE => {
            let options = dxf_options(command == DXF_ALL_FILE);
            unsafe { write_floors(stream, options.view()) }
        }
        _ => false,
    };
    out.finish(written)
}

#[no_mangle]
pub unsafe extern "C" fn printing() {
    quick_output(app().main.get(), PRINT_PLAN);
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn json_reader_enforces_the_callers_limit_on_the_open_file() {
        use std::os::windows::ffi::OsStrExt;
        let path = std::env::temp_dir().join(format!(
            "oa-bounded-json-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let name = path.as_os_str().encode_wide().collect::<Vec<_>>();
        let bytes = br#"{"value":13}"#;
        {
            use std::io::Write;
            std::fs::File::create_new(&path)
                .unwrap()
                .write_all(bytes)
                .unwrap();
        }
        let exact = read_bounded_json(&name, bytes.len());
        let short = read_bounded_json(&name, bytes.len() - 1);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(exact.unwrap().view().num(c"value"), 13.);
        assert!(short.is_none());
        assert!(read_json_file(&name).is_none());
    }

    fn w(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn pack(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0; data.len() * 2 + 4096];
        let mut len = 0;
        unsafe {
            let mut handle = null_mut();
            assert_ne!(CreateCompressor(4, std::ptr::null(), &mut handle), 0);
            let ok = Compress(
                handle,
                data.as_ptr(),
                data.len(),
                out.as_mut_ptr(),
                out.len(),
                &mut len,
            );
            CloseCompressor(handle);
            assert_ne!(ok, 0);
        }
        out.truncate(len);
        out
    }

    fn words(values: &[usize]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|&value| (value as u32).to_le_bytes())
            .collect()
    }

    fn tag(kind: i32, value: usize) -> usize {
        value << 3 | kind as usize
    }

    // An object whose 33 members appear in reverse order, inside a root.
    fn sample() -> (Vec<usize>, Vec<u8>) {
        let mut pool = b"\0items\0".to_vec();
        let mut records = vec![0, tag(OBJECT, 1), 1, tag(OBJECT, 33)];
        for i in (0..33).rev() {
            let name = pool.len();
            pool.extend_from_slice(format!("k{i:02}\0").as_bytes());
            pool.extend_from_slice(&f64::from(i).to_le_bytes());
            let value = pool.len();
            pool.extend_from_slice(format!("{i}\0").as_bytes());
            records.extend([name, tag(NUMBER, value)]);
        }
        (records, pool)
    }

    fn load(records: &[usize], extra: usize, pool: &[u8]) -> Option<*mut Json> {
        assemble(records.len() / 2, extra, pool.len(), |body| {
            body.copy_from_slice(&[&words(records), pool].concat());
            true
        })
    }

    #[test]
    fn catalogs_keep_file_order_and_find_sorted_members() {
        let (records, pool) = sample();
        let root = load(&records, 33, &pool).unwrap();
        unsafe {
            assert_eq!((*root).cap, i32::MIN);
            let items = PlanRef::from_raw(root).field(c"items");
            assert_eq!((items.count(), (*items.as_ptr()).cap), (33, -1));
            assert_eq!(items.at(0).key(), Some(c"k32"));
            assert_eq!(items.number(c"k00", -1.), 0.);
            assert_eq!(items.number(c"k17", -1.), 17.);
            assert_eq!(items.number(c"k32", -1.), 32.);
            assert!(!items.has(c"k33"));
            crate::drop(root);
        }
    }

    #[test]
    fn packed_catalogs_must_fill_their_exact_size() {
        let (records, pool) = sample();
        let frame = pack(&[words(&records), pool.clone()].concat());
        let count = records.len() / 2;
        let head = words(&[count, 33, pool.len()]);
        let root = catalog(&[head, frame.clone()].concat()).unwrap();
        unsafe { crate::drop(root) };
        let head = words(&[count, 33, pool.len() + 1]);
        assert!(catalog(&[head, frame].concat()).is_none());
        assert!(catalog(&[]).is_none());
        assert!(catalog(&words(&[1, 0, 1])).is_none());
        assert!(catalog(&words(&[0, 0, 1])).is_none());
        assert!(catalog(&words(&[2_000_000, 0, 1])).is_none());
    }

    #[test]
    fn damaged_catalog_records_are_rejected() {
        let (records, pool) = sample();
        let broken = |index: usize, value: usize| {
            let mut records = records.clone();
            records[index] = value;
            load(&records, 33, &pool).is_none()
        };
        assert!(broken(1, tag(ARRAY, 1)));
        assert!(broken(1, tag(OBJECT, 2)));
        assert!(broken(2, 0));
        assert!(broken(2, pool.len()));
        assert!(broken(3, tag(OBJECT, 32)));
        assert!(broken(3, tag(OBJECT, 1 << 28)));
        assert!(broken(5, tag(NUMBER, 7)));
        assert!(broken(5, tag(NUMBER, pool.len() + 1)));
        assert!(broken(5, tag(6, 0)));
        assert!(load(&records, 32, &pool).is_none());
        assert!(load(&records, 33, &pool[..pool.len() - 1]).is_none());
        assert!(load(&records, 33, &[]).is_none());
    }

    #[test]
    fn stock_meshes_come_from_matching_frames_only() {
        let first: Vec<u8> = (0..40).collect();
        let second: Vec<u8> = [-2i16, 300, 7]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let (a, b) = (pack(&first), pack(&second));
        let index = words(&[46, 2, 0, 0, 40, a.len(), 46, a.len() + b.len()]);
        let data = [index, a, b].concat();
        assert_eq!(stock_mesh(&data, 40, 6).as_deref(), Some(&[-2, 300, 7][..]));
        assert_eq!(stock_mesh(&data, 0, 40).unwrap().len(), 20);
        for (offset, size) in [(0, 38), (2, 38), (40, 8), (46, 0), (99, 2)] {
            assert!(stock_mesh(&data, offset, size).is_none());
        }
        assert!(stock_mesh(&data[..data.len() - 1], 40, 6).is_none());
        assert!(stock_mesh(&data[..20], 0, 40).is_none());
        assert!(stock_mesh(&[], 0, 40).is_none());
    }

    #[test]
    fn text_never_exceeds_the_native_buffer() {
        let mut out = [7u16; 5];
        unsafe {
            assert!(put_wide(out.as_mut_ptr(), 4, &w("abc")));
            assert_eq!(out, [97, 98, 99, 0, 7]);
            assert!(!put_wide(out.as_mut_ptr(), 4, &w("abcd")));
            assert_eq!(out, [0, 98, 99, 0, 7]);
            assert!(wide_units(std::ptr::null()).is_empty());
            assert!(wide_units(out.as_ptr()).is_empty());
        }
    }

    #[test]
    fn stages_stay_beside_the_destination() {
        let stage = |path: &str| stage_path(&w(path), 12).map(|s| String::from_utf16(&s).unwrap());
        assert_eq!(
            stage("C:\\p\\a.house").as_deref(),
            Some("C:\\p\\a.house.12.tmp")
        );
        let long = stage(&format!("C:\\p\\{}.house", "n".repeat(240))).unwrap();
        assert!(long.starts_with("C:\\p\\.oa-0000000c-") && long.ends_with(".tmp"));
        assert_eq!(long.len(), "C:\\p\\".len() + 25);
        for path in [
            "",
            "C:\\p\\",
            "a:b",
            "NUL",
            "nul.house",
            "Com1 .txt",
            "lpt\u{b2}",
        ] {
            assert!(stage(path).is_none(), "{path}");
        }
        assert!(stage("com.house").is_some() && stage("com10.house").is_some());
        assert!(stage(&"x".repeat(32_731)).is_none());
    }

    #[test]
    fn exports_keep_the_selected_format() {
        let ok = |name: &str, format: &str| matches_format(&w(name), &w(format));
        assert!(ok("a.PNG", "png") && ok("a.jpeg", "jpg") && ok("a.htm", "html"));
        assert!(!ok("a.house", "png") && !ok("png", "png") && !ok(".png", "png"));
        assert!(!ok("a.png", "") && !ok("a:b.png", "png") && !ok("con.png", "png"));
    }

    #[test]
    fn suggested_names_are_valid_files() {
        let name = |title: &CStr, suffix: &CStr| unsafe {
            let out = PathBuffer::new();
            export_filename(
                out.0,
                title.as_ptr().cast_mut(),
                suffix.as_ptr().cast_mut(),
                wide_ptr!(".pdf"),
            );
            String::from_utf16(wide_units(out.0)).unwrap()
        };
        assert_eq!(name(c"  A/B:  plan. ", c""), "A B plan.pdf");
        assert_eq!(name(c"Plan", c"3D"), "Plan - 3D.pdf");
        assert_eq!(name(c"aux", c""), "_aux.pdf");
        let long = std::ffi::CString::new("x".repeat(5000)).unwrap();
        assert_eq!(name(&long, c"3D").len(), 224);
    }

    #[test]
    fn schedule_resolves_doors_and_polylines_and_stops_at_a_short_write() {
        let drawing = json::Owned::from_bytes(
            br#"{
            "levels":[{"id":"a","name":"=Lower"}],
            "walls":[{"id":"w","levelId":"a","height":100,"thickness":6,"a":{"x":0},"b":{"x":12}}],
            "openings":[{"wallId":"w","kind":"door","width":30},{"wallId":"lost","width":800}],
            "mepRuns":[{"levelId":"a","kind":"run","pts":[{},{"x":3,"y":4},{"x":3,"y":11}]}]
        }"#,
        )
        .unwrap();
        let lib = json::Owned::from_bytes(br#"{"styles":[{"label":"Door A"}]}"#).unwrap();
        let mut output = Vec::new();
        schedule(&mut output, lib.view(), drawing.view()).unwrap();
        assert!(output.starts_with(b"\xef\xbb\xbfFloor,"));
        let text = std::str::from_utf8(&output).unwrap();
        assert!(text.contains("\"'=Lower\",openings,\"Door A\",30,0,0,0.0000,0.0000\r\n"));
        assert!(text.ends_with("\"'=Lower\",mepRuns,\"run\",0,0,0,1.0000,0.0000\r\n"));
        assert!(!text.contains("800"));
        let mut short = vec![0; output.len() - 1];
        assert!(schedule(&mut short.as_mut_slice(), lib.view(), drawing.view()).is_err());
        assert_eq!(short, output[..short.len()]);
    }

    #[test]
    fn spreadsheet_cells_quote_text_and_disarm_formulas() {
        assert_eq!(quoted_cell(b""), b"\"\"");
        assert_eq!(quoted_cell(b"6\" wall, x"), b"\"6\"\" wall, x\"");
        assert_eq!(quoted_cell(b"=1+1"), b"\"'=1+1\"");
        assert_eq!(quoted_cell(b"\tx"), b"\"'\tx\"");
    }
}

#[cfg(test)]
#[test]
fn a_helper_process_does_not_hold_a_file_being_saved() {
    let name = std::env::temp_dir().join(format!("oa-helper-{}.txt", std::process::id()));
    let units: Vec<u16> = name.to_str().unwrap().encode_utf16().collect();
    let path = DrawingPath::new(&units).unwrap();
    let file = StagedFile::create(&path).unwrap();
    let mut helper = std::process::Command::new("ping")
        .args(["-n", "10", "127.0.0.1"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let saved = file.write_all(b"plan");
    let running = helper.try_wait().unwrap().is_none();
    helper.kill().unwrap();
    helper.wait().unwrap();
    assert!(running && saved);
    assert_eq!(std::fs::read(&name).unwrap(), b"plan");
    std::fs::remove_file(&name).unwrap();
}
