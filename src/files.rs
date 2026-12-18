//! Embedded catalogs, drawing files and desktop exports.
use crate::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{c_void, CStr};
use std::mem::{size_of, zeroed};
use std::ptr::{addr_of, null_mut};
use std::rc::Rc;
use std::slice;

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

// The main executable stays mapped for the lifetime of the process.
fn resource(id: usize) -> Option<&'static [u8]> {
    unsafe {
        let entry = FindResourceW(null_mut(), id as *mut u16, 10 as *mut u16);
        if entry.is_null() {
            return None;
        }
        let len = SizeofResource(null_mut(), entry) as usize;
        let data = LockResource(LoadResource(null_mut(), entry)).cast::<u8>();
        if data.is_null() || len == 0 {
            return None;
        }
        Some(slice::from_raw_parts(data, len))
    }
}

fn unpack(frame: &[u8], output: &mut [u8]) -> bool {
    unsafe {
        let mut handle = null_mut();
        if CreateDecompressor(4, std::ptr::null(), &mut handle) == 0 {
            return false;
        }
        let mut bytes = 0;
        let ok = Decompress(
            handle,
            frame.as_ptr(),
            frame.len(),
            output.as_mut_ptr(),
            output.len(),
            &mut bytes,
        );
        CloseDecompressor(handle);
        ok != 0 && bytes == output.len()
    }
}

fn word(data: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(offset..offset + 4)?.try_into().ok()?) as usize)
}

// tools/resources.rs emits one record for each immutable Json node. The
// records decompress directly into spare space in the child pointer array.
// Once every record has been read we reuse that space for the pointers.
// Regular plans and copies of templates remain independently editable.
unsafe fn populate(
    root: *mut Json,
    count: usize,
    slots: usize,
    records: &[u8],
    pool: &[u8],
) -> Option<()> {
    if pool.last() != Some(&0) {
        return None;
    }
    let string = |offset: usize| -> Option<*mut i8> {
        (offset < pool.len()).then(|| pool.as_ptr().add(offset).cast_mut().cast())
    };
    let mut cursor = 1;
    let mut used = 0;
    let links = root.add(count).cast::<*mut Json>();
    for i in 0..count {
        let item = &mut *root.add(i);
        let key = word(records, i * 8)?;
        if key != 0 {
            item.key = string(key)?;
        }
        let tag = word(records, i * 8 + 4)?;
        let value = tag >> 3;
        item.cap = -2;
        item.kind = (tag & 7) as i32;
        match item.kind {
            ARRAY | OBJECT => {
                item.child = links.add(used);
                item.n = value as i32;
                item.cap = if i != 0 && item.kind == OBJECT && value >= 32 {
                    used += value;
                    -1 // Sorted index follows the ordinary child array.
                } else {
                    -2
                };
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
    if used + 1 != slots || cursor != count || (*root).kind != OBJECT {
        return None;
    }
    Some(())
}

unsafe fn connect(root: *mut Json, count: usize) -> Option<()> {
    let mut cursor = 1;
    for i in 0..count {
        let item = &*root.add(i);
        let n = item.n as usize;
        if n > 0 {
            let children = slice::from_raw_parts_mut(item.child, n);
            for child in children.iter_mut() {
                *child = root.add(cursor);
                if item.kind == OBJECT && (**child).key.is_null() {
                    return None;
                }
                cursor += 1;
            }
            if item.cap == -1 {
                let sorted = slice::from_raw_parts_mut(item.child.add(n), n);
                sorted.copy_from_slice(children);
                sorted.sort_unstable_by_key(|p| CStr::from_ptr((**p).key).to_bytes());
            }
        }
    }
    // The JSON destructor recognizes this marker only at an arena root.
    (*root).cap = i32::MIN;
    Some(())
}

unsafe fn catalog(data: &[u8]) -> Option<*mut Json> {
    let count = word(data, 0)?;
    let extra = word(data, 4)?;
    let chars = word(data, 8)?;
    if count == 0 || count > 1_000_000 || extra > count || chars > 32 * 1024 * 1024 {
        return None;
    }
    let nodes = count * size_of::<Json>();
    let slots = count + extra;
    let bytes = nodes + slots * size_of::<*mut Json>() + chars;
    let base = calloc(1, bytes).cast::<u8>();
    if base.is_null() {
        return None;
    }
    let root = base.cast::<Json>();
    let size = 8 * count + chars;
    let body = slice::from_raw_parts_mut(base.add(bytes - size), size);
    let (records, pool) = if unpack(&data[12..], body) {
        body.split_at(8 * count)
    } else {
        free(base.cast());
        return None;
    };
    if populate(root, count, slots, records, pool).is_none() || connect(root, count).is_none() {
        free(base.cast());
        return None;
    }
    Some(root)
}

pub(crate) unsafe fn drop_catalog(root: *mut Json) {
    free(root.cast());
}

unsafe fn library() -> Option<Library> {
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
    Some(Library {
        data: catalog(resource(101)?)?,
        models: base.as_ptr().cast_mut(),
        bytes: base.len(),
        stock: stock.as_ptr().cast_mut(),
        stock_bytes,
    })
}

#[no_mangle]
pub unsafe extern "C" fn embedded_library() -> Library {
    library().unwrap_or_else(|| zeroed())
}

// A render can invoke callbacks which load another object. Rc keeps an active
// mesh alive even when recursive rendering evicts it from the per-thread cache.
pub(crate) enum Mesh {
    Original(*const i16),
    Stock(Rc<[i16]>),
}
impl Mesh {
    pub(crate) fn as_ptr(&self) -> *const i16 {
        match self {
            Self::Original(p) => *p,
            Self::Stock(v) => v.as_ptr(),
        }
    }
}

thread_local! {
    static CACHE: RefCell<VecDeque<(usize, Rc<[i16]>)>> = const { RefCell::new(VecDeque::new()) };
}

// The caller checks bounds in the original, uncompressed address space.
pub(crate) unsafe fn mesh(
    bank: *const u8,
    stock: bool,
    offset: usize,
    size: usize,
) -> Option<Mesh> {
    if !stock {
        return Some(Mesh::Original(bank.add(offset).cast()));
    }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, words)) = cache.iter().find(|(key, _)| *key == offset) {
            return (words.len() * 2 == size).then(|| Mesh::Stock(words.clone()));
        }
        let data = resource(105)?;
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
            || word(data, i + 8)? != offset + size
            || size > 1_048_576
            || size % 2 != 0
        {
            return None;
        }
        let start = 16 + frames * 8;
        let frame = data.get(start + word(data, i + 4)?..start + word(data, i + 12)?)?;
        let mut words = Rc::<[i16]>::new_uninit_slice(size / 2);
        let raw = Rc::get_mut(&mut words)?.as_mut_ptr().cast::<u8>();
        std::ptr::write_bytes(raw, 0, size);
        if !unpack(frame, slice::from_raw_parts_mut(raw, size)) {
            return None;
        }
        let words = words.assume_init();
        let mut total = size + cache.iter().map(|(_, v)| v.len() * 2).sum::<usize>();
        while cache.len() >= 64 || total > 1_048_576 {
            total -= cache.pop_front()?.1.len() * 2;
        }
        cache.push_back((offset, words.clone()));
        Some(Mesh::Stock(words))
    })
}

// Long path buffers live on the heap. Nested dialogs have a limited stack.
#[no_mangle]
pub unsafe extern "C" fn file_buffer() -> *mut u16 {
    let path = resize(null_mut(), 32_768 * size_of::<u16>()).cast::<u16>();
    *path = 0;
    path
}

unsafe fn units_of<'a>(s: *const u16) -> &'a [u16] {
    if s.is_null() {
        &[]
    } else {
        slice::from_raw_parts(s, wcslen(s.cast_mut()))
    }
}

fn leaf(path: &[u16]) -> &[u16] {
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
    while base.last() == Some(&32) {
        base = &base[..base.len() - 1];
    }
    matches!(base, [_, _, _, 48..=57 | 0xb9 | 0xb2 | 0xb3])
        && (same_ascii(&base[..3], "com") || same_ascii(&base[..3], "lpt"))
        || ["con", "nul", "aux", "prn", "conin$", "conout$"]
            .iter()
            .any(|key| same_ascii(base, key))
}

fn wide_z(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

unsafe fn show_message(text: &str) {
    notice(wide_z(text).as_mut_ptr());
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
    // The picker appends extensions only to names without one. Never write
    // an export over a plan chosen with a different extension.
    let name = leaf(units_of(path));
    let expected = units_of(ext);
    if !expected.is_empty() && !name.contains(&58) && !reserved_name(name) {
        if let Some(dot) = name.iter().rposition(|&ch| ch == 46).filter(|&i| i > 0) {
            let suffix = &name[dot + 1..];
            if same_ascii(suffix, &String::from_utf16_lossy(expected))
                || same_ascii(expected, "jpg") && same_ascii(suffix, "jpeg")
                || same_ascii(expected, "html") && same_ascii(suffix, "htm")
            {
                return true;
            }
        }
    }
    if same_ascii(expected, "house") && !plan_target(path) {
        show_message(
            "Chief Architect .plan files are import-only. Choose a .house file to save your work.",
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
    let path = file_buffer();
    if select_file(path, save, ext, filter) {
        path
    } else {
        free(path.cast());
        null_mut()
    }
}

unsafe fn title_part(text: *const i8) -> Vec<u16> {
    if text.is_null() {
        return Vec::new();
    }
    // We use at most 220 UTF-16 units. A very long drawing title must
    // not trigger an allocation proportional to the entire source string.
    let bytes = CStr::from_ptr(text).to_bytes();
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

unsafe fn finish_name(out: *mut u16, mut name: Vec<u16>, suffix: *const u16) {
    if reserved_name(&name) {
        name.insert(0, 95);
    }
    name.extend_from_slice(units_of(suffix));
    name.push(0);
    if name.len() <= 32_768 {
        std::ptr::copy_nonoverlapping(name.as_ptr(), out, name.len());
    } else {
        *out = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn media_filename(name: *mut u16, title: *mut i8, extension: *mut u16) {
    let mut base = title_part(title);
    base.truncate(220);
    if let Some(dot) = base.iter().rposition(|&ch| ch == 46) {
        let ext = &base[dot..];
        if same_ascii(ext, &String::from_utf16_lossy(units_of(extension)))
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
    finish_name(name, base, extension);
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

#[no_mangle]
pub unsafe extern "C" fn export_filename(
    name: *mut u16,
    title: *mut i8,
    suffix: *mut i8,
    extension: *mut u16,
) {
    let mut base = filename_part(&title_part(title), 220);
    if base.is_empty() {
        let file = leaf(units_of(addr_of!(app.path).cast()));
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
    finish_name(name, base, extension);
}

#[no_mangle]
pub unsafe extern "C" fn read_plan(path: *mut u16) -> *mut Json {
    use std::ffi::OsString;
    use std::io::Read;
    use std::os::windows::ffi::OsStringExt;
    let Ok(mut file) = std::fs::File::open(OsString::from_wide(units_of(path))) else {
        return null_mut();
    };
    let size = file.metadata().map(|info| info.len()).unwrap_or(0);
    if size == 0 || size > 32 * 1024 * 1024 {
        return null_mut();
    }
    let mut buf = vec![0u8; size as usize];
    if file.read_exact(&mut buf).is_err() {
        return null_mut();
    }
    parse(buf.as_mut_ptr().cast(), buf.len())
}

// Stage beside the destination, keeping long names within component limits.
// Never truncate an existing stage file, even after an earlier failed save.
#[no_mangle]
pub unsafe extern "C" fn saving_name(path: *mut u16, temp: *mut u16) -> bool {
    let full = units_of(path);
    let name = leaf(full);
    if name.is_empty()
        || name.contains(&58)
        || reserved_name(name)
        || full.len() > 32_730
        || temp.is_null()
    {
        return false;
    }
    let pid = GetCurrentProcessId();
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
    let suffix = wide_z(&tail);
    std::ptr::copy_nonoverlapping(prefix.as_ptr(), temp, prefix.len());
    std::ptr::copy_nonoverlapping(suffix.as_ptr(), temp.add(prefix.len()), suffix.len());
    true
}

#[no_mangle]
pub unsafe extern "C" fn saving(path: *mut u16, temp: *mut u16) -> *mut c_void {
    if !saving_name(path, temp) {
        return null_mut();
    }
    _wfopen(temp, [119u16, 98, 120, 0].as_mut_ptr()) // wbx
}

#[no_mangle]
pub unsafe extern "C" fn begin_output(out: *mut FileOutput, target: *mut u16) -> *mut c_void {
    let temp = file_buffer();
    let stream = saving(target, temp);
    if stream.is_null() {
        free(temp.cast());
        *out = zeroed();
    } else {
        *out = FileOutput {
            target,
            temp,
            stream,
        };
    }
    stream
}

#[no_mangle]
pub unsafe extern "C" fn close_output(stream: *mut c_void, written: bool) -> bool {
    let ok = written && ferror(stream) == 0 && fflush(stream) == 0 && _commit(_fileno(stream)) == 0;
    fclose(stream) == 0 && ok
}

#[no_mangle]
pub unsafe extern "C" fn end_output(out: *mut FileOutput, written: bool) -> bool {
    if (*out).stream.is_null() {
        return false;
    }
    const REPLACE_EXISTING: u32 = 1;
    const WRITE_THROUGH: u32 = 8;
    let ok = close_output((*out).stream, written)
        && MoveFileExW((*out).temp, (*out).target, REPLACE_EXISTING | WRITE_THROUGH) != 0;
    if !ok {
        DeleteFileW((*out).temp);
    }
    free((*out).temp.cast());
    *out = zeroed();
    ok
}

#[no_mangle]
pub unsafe extern "C" fn save_bytes(path: *mut u16, text: *mut i8) -> bool {
    let mut out = zeroed();
    let stream = begin_output(&mut out, path);
    !stream.is_null() && end_output(&mut out, fputs(text, stream) >= 0)
}

#[no_mangle]
pub unsafe extern "C" fn csv_cell(stream: *mut c_void, value: *mut i8) {
    let data = CStr::from_ptr(value).to_bytes();
    fputc(34, stream);
    // Preserve spreadsheet formula escaping, including leading tab or CR.
    if data.first().is_some_and(|c| b"=+-@\t\r".contains(c)) {
        fputc(39, stream);
    }
    for &ch in data {
        if ch == 34 {
            fputc(34, stream);
        }
        fputc(ch as i32, stream);
    }
    fputc(34, stream);
}

fn key(name: &'static CStr) -> *mut i8 {
    name.as_ptr().cast_mut()
}

unsafe fn schedule(stream: *mut c_void) {
    fputs(key(c"\xef\xbb\xbfFloor,Category,Item,Width (in),Depth (in),Height (in),Length (ft),Area (sq ft)\r\n"), stream);
    let p = plan();
    let levels = get(p, key(c"levels"));
    for i in 0..count(levels) {
        let floor = at(levels, i);
        let mut faces = detect(p, id(floor));
        for j in 0..faces.n {
            let room = &*faces.room.add(j as usize);
            csv_cell(stream, text(floor, key(c"name")));
            fputs(key(c",Room,"), stream);
            csv_cell(stream, text(room.tag, key(c"name")));
            fprintf(stream, key(c",,,,,%.3f\r\n"), room.area / 144.0);
        }
        free_faces(&mut faces);
        for (kind, group) in [
            c"walls",
            c"openings",
            c"objects",
            c"stairs",
            c"beams",
            c"mepRuns",
        ]
        .into_iter()
        .enumerate()
        {
            let items = get(p, key(group));
            for j in 0..count(items) {
                let item = at(items, j);
                let parent = if kind == 1 { host(p, item) } else { item };
                if !is(parent, key(c"levelId"), id(floor)) {
                    continue;
                }
                csv_cell(stream, text(floor, key(c"name")));
                fprintf(stream, key(c",%s,"), group.as_ptr());
                let label = match kind {
                    2 => text(definition(app.lib, item), key(c"name")),
                    1 => text(definition(app.lib, item), key(c"label")),
                    _ => text(item, key(c"kind")),
                };
                csv_cell(stream, if *label == 0 { key(group) } else { label });
                let mut len = length(vec(item));
                let points = get(item, key(c"pts"));
                for t in 1..count(points) {
                    len += dist(xy(at(points, t - 1)), xy(at(points, t)));
                }
                let width = number(item, key(c"width"), num(item, key(c"thickness")));
                let depth = num(item, key(c"depth"));
                let height = num(item, key(c"height"));
                fprintf(
                    stream,
                    key(c",%.4g,%.4g,%.4g,%.4f,%.4f\r\n"),
                    width,
                    depth,
                    height,
                    len / 12.0,
                    len * height / 144.0,
                );
            }
        }
    }
}

unsafe fn dxf(stream: *mut c_void, all: bool) -> bool {
    let options = node(OBJECT);
    setbool(options, key(c"all"), all);
    setbool(options, key(c"centerlines"), true);
    for field in [c"aci", c"fills", c"patterns"] {
        setbool(options, key(field), false);
    }
    let ok = dxf_write(stream, options);
    crate::drop(options);
    ok
}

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
    let path = select_path(
        true,
        wide_z(extension).as_mut_ptr(),
        wide_z(filter).as_mut_ptr(),
    );
    let result = path.is_null() || write_export(path, command);
    free(path.cast());
    result
}

#[no_mangle]
pub unsafe extern "C" fn write_export(path: *mut u16, command: i32) -> bool {
    let model = model_options(command);
    if !model.is_null() {
        setbool(model, key(c"zip"), false);
        let result = save_model(path, model);
        crate::drop(model);
        return result;
    }
    let mut out = zeroed();
    let stream = begin_output(&mut out, path);
    if stream.is_null() {
        return false;
    }
    let written = match command {
        PDF_FILE | PNG_FILE => write_drawing(stream, command == PDF_FILE),
        IFC_FILE => write_ifc(stream),
        ESTIMATE_FILE => estimate_csv(stream),
        CSV_FILE => {
            schedule(stream);
            true
        }
        DXF_FILE | DXF_ALL_FILE => dxf(stream, command == DXF_ALL_FILE),
        _ => false,
    };
    end_output(&mut out, written)
}

#[no_mangle]
pub unsafe extern "C" fn printing() {
    quick_output(app.main, PRINT_PLAN);
}
