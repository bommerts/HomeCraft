//! Backups of saved plans, recovery copies and drawings sent by the desktop.
//!
//! Paths and text are owned here. Raw pointers appear only where values enter
//! or leave through the native ABI, Win32 or the CRT-owned JSON tree.
use crate::files::{path_leaf, put_wide, wide_units};
use crate::*;
use std::collections::{BTreeSet, VecDeque};
use std::ffi::{CStr, CString, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{addr_of, addr_of_mut};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

const MB: u64 = 1024 * 1024;
const ARCHIVE_FILES: usize = 512;
const ARCHIVE_BYTES: u64 = 512 * MB;
const INDEX_BYTES: u64 = MB;
const PLAN_BYTES: u64 = 32 * MB;
const RECOVERY_FILES: usize = 30;
const RECOVERY_BYTES: u64 = 256 * MB;
const LIST_LIMIT: usize = 4096;
// Archive and recovery paths cross the ABI in shorter buffers.
const FOLDER_UNITS: usize = 1024;
const AUTO_SAVE: &str = "_auto_save.house";

struct Folders {
    autos: Option<Wide>,
    legacy_file: Option<Wide>,
    legacy: [Option<Wide>; 2],
}

// archive_root lends this address to native callers, so it must never move.
static ROOT: [AtomicU16; FOLDER_UNITS] = [const { AtomicU16::new(0) }; FOLDER_UNITS];
static FOLDERS: Mutex<Folders> = Mutex::new(Folders {
    autos: None,
    legacy_file: None,
    legacy: [None, None],
});
// Holding the .live file open tells other editors that a copy is in use.
static LIVE: Mutex<Option<OwnedHandle>> = Mutex::new(None);
static PENDING: Mutex<VecDeque<DrawingPath>> = Mutex::new(VecDeque::new());

// Never hold a lock while showing a dialog: its message loop can return here.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Windows text with exactly one NUL, at the end.
#[derive(Clone)]
struct Wide(Vec<u16>);

impl Wide {
    fn new(text: &[u16]) -> Self {
        let text = text.split(|&c| c == 0).next().unwrap_or_default();
        Self(text.iter().copied().chain([0]).collect())
    }

    fn units(&self) -> &[u16] {
        &self.0[..self.0.len() - 1]
    }

    // The Win32 declarations use mutable pointers even for text they only
    // read. Never pass this to a function which writes its argument.
    fn as_ptr(&self) -> *mut u16 {
        self.0.as_ptr().cast_mut()
    }
}

fn utf16_text(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn c_text(text: &[u16]) -> Option<CString> {
    CString::new(String::from_utf16(text).ok()?).ok()
}

fn key(name: &'static CStr) -> *mut i8 {
    name.as_ptr().cast_mut()
}

fn join(dir: &[u16], leaf: &[u16]) -> Option<Wide> {
    if dir.is_empty() || leaf.is_empty() || dir.len() + leaf.len() + 2 > FOLDER_UNITS {
        return None;
    }
    Some(Wide::new(&[dir, &[92], leaf].concat()))
}

// The CRT's default locale only folds ASCII letters.
fn fold(c: u16) -> u16 {
    if (65..=90).contains(&c) {
        c + 32
    } else {
        c
    }
}

fn same_text(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&a, &b)| fold(a) == fold(b))
}

// The ending is always ASCII.
fn has_suffix(text: &[u16], end: &str) -> bool {
    text.len().checked_sub(end.len()).is_some_and(|start| {
        text[start..]
            .iter()
            .zip(end.bytes())
            .all(|(&a, b)| fold(a) == fold(u16::from(b)))
    })
}

// SAFETY: the wrappers below hand Win32 NUL-terminated text which outlives the
// call, and return plain values. The file functions require nothing more.

fn attributes(path: &Wide) -> io::Result<u32> {
    match unsafe { GetFileAttributesW(path.as_ptr()) } {
        u32::MAX => Err(io::Error::last_os_error()),
        flags => Ok(flags),
    }
}

fn file_info(path: &Wide) -> io::Result<_WIN32_FILE_ATTRIBUTE_DATA> {
    let mut info = _WIN32_FILE_ATTRIBUTE_DATA::default();
    let out = (&raw mut info).cast::<c_void>();
    // SAFETY: out has the type which GetFileExInfoStandard fills in.
    if unsafe { GetFileAttributesExW(path.as_ptr(), GetFileExInfoStandard, out) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

// Unlike std::fs::remove_file, this leaves read-only files alone.
fn delete_file(path: &Wide) -> bool {
    unsafe { DeleteFileW(path.as_ptr()) != 0 }
}

// Windows refuses to remove a directory which still holds files.
fn remove_if_empty(dir: &Wide) {
    unsafe { RemoveDirectoryW(dir.as_ptr()) };
}

fn copy_new(from: &Wide, to: &Wide) -> bool {
    unsafe { CopyFileW(from.as_ptr(), to.as_ptr(), 1) != 0 }
}

// Replace the target and wait until the move reaches the disk.
fn replace_file(from: &Wide, to: &Wide) -> bool {
    unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 1 | 8) != 0 }
}

// A new file nobody else can open. Windows deletes it with its last handle.
fn exclusive(path: &Wide) -> Option<OwnedHandle> {
    const READ_WRITE: u32 = 0xc000_0000;
    const CREATE_NEW: u32 = 1;
    const TEMPORARY_DELETE_ON_CLOSE: u32 = 0x0400_0100;
    // SAFETY: INVALID_HANDLE_VALUE is -1. Anything else is ours to close.
    unsafe {
        let file = CreateFileW(
            path.as_ptr(),
            READ_WRITE,
            0,
            null_mut(),
            CREATE_NEW,
            TEMPORARY_DELETE_ON_CLOSE,
            null_mut(),
        );
        (file as isize != -1).then(|| OwnedHandle::from_raw_handle(file))
    }
}

fn full_path(path: &[u16]) -> Option<Vec<u16>> {
    let path = Wide::new(path);
    let mut full = vec![0; DRAWING_PATH_UNITS];
    let capacity = full.len() as u32;
    // SAFETY: the API receives the length of the output it may fill.
    let n = unsafe { GetFullPathNameW(path.as_ptr(), capacity, full.as_mut_ptr(), null_mut()) };
    if n == 0 || n >= capacity {
        return None;
    }
    full.truncate(n as usize);
    Some(full)
}

fn save(path: &Wide, data: &CStr) -> bool {
    let Some(target) = DrawingPath::new(path.units()) else {
        return false;
    };
    StagedFile::create(&target).is_some_and(|out| out.write_all(data.to_bytes()))
}

fn folder(path: &Wide, create: bool) -> bool {
    if path.units().is_empty() {
        return false;
    }
    if create {
        // SAFETY: as above. An existing folder is reported by its attributes.
        unsafe { CreateDirectoryW(path.as_ptr(), null_mut()) };
    }
    attributes(path).is_ok_and(|flags| flags & 16 != 0 && flags & 1024 == 0)
}

// An ordinary file, not a directory or a link to somewhere else.
fn plain(flags: u32) -> bool {
    flags & (16 | 1024) == 0
}

fn plain_file(path: &Wide) -> bool {
    attributes(path).is_ok_and(plain)
}

fn not_found(error: &io::Error) -> bool {
    error.raw_os_error() == Some(2)
}

// Whole milliseconds, which a JSON number represents exactly.
fn milliseconds(t: _FILETIME) -> u64 {
    ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) / 10_000
}

/// Owns an editable tree allocated by the json module.
struct Tree(*mut Json);

impl Tree {
    // SAFETY: root must be null or an editable tree owned by the caller.
    unsafe fn from_raw(root: *mut Json) -> Option<Self> {
        (!root.is_null()).then_some(Self(root))
    }

    fn array() -> Self {
        Self(node(ARRAY))
    }

    fn items(&self) -> &[*mut Json] {
        // SAFETY: a node owns exactly n child pointers, and this borrow keeps
        // the tree alive. Nothing here edits a tree while reading its items.
        unsafe {
            match (*self.0).n {
                n if n > 0 => std::slice::from_raw_parts((*self.0).child, n as usize),
                _ => &[],
            }
        }
    }

    fn into_raw(self) -> *mut Json {
        std::mem::ManuallyDrop::new(self).0
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        // SAFETY: this value owns the whole tree.
        unsafe { crate::drop(self.0) };
    }
}

// SAFETY: j must be null or a live node.
unsafe fn json_text(j: *mut Json, name: &'static CStr) -> CString {
    let value = text(j, key(name));
    if value.is_null() {
        CString::default()
    } else {
        CStr::from_ptr(value).to_owned()
    }
}

pub(crate) fn target_allowed(path: &[u16]) -> bool {
    if path.is_empty() || path.len() > 32_730 {
        return false;
    }
    let name = path_leaf(path);
    let mut base = name;
    while let [rest @ .., 32 | 46] = base {
        base = rest;
    }
    !base.is_empty()
        && !name.contains(&58)
        && !has_suffix(base, ".plan")
        && !has_suffix(base, ".caproj")
}

#[no_mangle]
pub unsafe extern "C" fn plan_target(path: *mut u16) -> bool {
    target_allowed(wide_units(path))
}

/// A drawing name always fits the editor's path field, including its
/// terminator. Preserve Windows code units exactly, including names not
/// representable in UTF-8. An empty path means an untitled plan.
#[derive(Clone)]
pub struct DrawingPath(Wide);

impl Default for DrawingPath {
    fn default() -> Self {
        Self(Wide::new(&[]))
    }
}

impl DrawingPath {
    pub fn new(units: &[u16]) -> Option<Self> {
        (units.len() < DRAWING_PATH_UNITS && !units.contains(&0)).then(|| Self(Wide::new(units)))
    }

    /// # Safety
    /// The host must supply a readable terminated string. Copy before
    /// running any prompt that can reenter the editor or change the path.
    pub unsafe fn from_native(path: *const u16) -> Option<Self> {
        if path.is_null() {
            return None;
        }
        // SAFETY: the input is borrowed only for the duration of this copy.
        Self::new(unsafe { wide_units(path) })
    }

    pub fn units(&self) -> &[u16] {
        self.0.units()
    }

    pub fn is_empty(&self) -> bool {
        self.units().is_empty()
    }

    /// Read-only pointer for legacy APIs whose declaration omits const.
    pub fn as_ptr(&self) -> *mut u16 {
        self.0.as_ptr()
    }

    pub fn has_extension(&self, suffix: &str) -> bool {
        has_suffix(self.units(), suffix)
    }

    pub fn allowed_target(&self) -> bool {
        target_allowed(self.units())
    }

    pub fn matches(&self, other: &Self) -> bool {
        same_text(self.units(), other.units())
    }

    pub fn same_file_name(&self, other: &Self) -> bool {
        // SAFETY: both paths are terminated and neither is modified.
        unsafe { CompareStringOrdinal(self.as_ptr(), -1, other.as_ptr(), -1, 1) == 2 }
    }

    pub fn exists(&self) -> bool {
        attributes(&self.0).is_ok()
    }

    pub fn current(editor: &App) -> Self {
        let field = editor.path.as_array_of_cells();
        let Some(n) = field.iter().position(|c| c.get() == 0) else {
            return Self::default();
        };
        Self(Wide(field[..=n].iter().map(|c| c.get()).collect()))
    }

    pub fn store(&self, editor: &App) {
        // The constructor checks capacity. Copy through the terminator only,
        // with no long-lived reference into the editor across a dialog.
        for (dest, unit) in editor
            .path
            .as_array_of_cells()
            .iter()
            .zip(self.units().iter().copied().chain([0]))
        {
            dest.set(unit);
        }
    }
}

fn drawing_path(path: &[u16]) -> bool {
    [
        ".house", ".plan", ".caproj", ".json", ".ifc", ".dxf", ".dwg",
    ]
    .iter()
    .any(|end| has_suffix(path, end))
}

/// # Safety
/// The drop handle belongs to the current WM_DROPFILES message and must
/// remain valid until this function returns.
pub unsafe fn drawing_from_drop(files: *mut c_void) -> Option<DrawingPath> {
    let n = if files.is_null() {
        0
    } else {
        DragQueryFileW(files, u32::MAX, null_mut(), 0)
    };
    for i in 0..n {
        let len = DragQueryFileW(files, i, null_mut(), 0) as usize;
        if len == 0 || len >= DRAWING_PATH_UNITS {
            continue;
        }
        let mut name = vec![0; len + 1];
        let copied = DragQueryFileW(files, i, name.as_mut_ptr(), name.len() as u32);
        if copied as usize == len && drawing_path(&name[..len]) {
            return DrawingPath::new(&name[..len]);
        }
    }
    None
}

#[no_mangle]
pub unsafe extern "C" fn dropped_drawing(files: *mut c_void, path: *mut u16) -> bool {
    if path.is_null() {
        return false;
    }
    let drawing = drawing_from_drop(files);
    put_wide(
        path,
        DRAWING_PATH_UNITS,
        drawing.as_ref().map_or(&[], DrawingPath::units),
    );
    drawing.is_some()
}

#[no_mangle]
pub unsafe extern "C" fn plan_argument(argc: i32, argv: *mut *mut u16, path: *mut u16) -> bool {
    let args: &[*mut u16] = if argv.is_null() || argc <= 0 {
        &[]
    } else {
        std::slice::from_raw_parts(argv, argc as usize)
    };
    let full = args
        .iter()
        .skip(1)
        .map(|&arg| wide_units(arg))
        .filter(|arg| drawing_path(arg) && arg.first() != Some(&45))
        .find_map(full_path);
    put_wide(
        path,
        DRAWING_PATH_UNITS,
        full.as_deref().unwrap_or_default(),
    );
    full.is_some()
}

const OPEN_DRAWING: u64 = 1329672241;
const PENDING_LIMIT: usize = 16;

pub fn take_drawing() -> Option<DrawingPath> {
    lock(&PENDING).pop_front()
}

pub fn clear_drawing_requests() {
    lock(&PENDING).clear();
}

// The caller releases the path with the CRT's free.
#[no_mangle]
pub unsafe extern "C" fn next_drawing() -> *mut u16 {
    let Some(path) = take_drawing() else {
        return null_mut();
    };
    let n = path.units().len() + 1;
    let out = resize(null_mut(), n * size_of::<u16>()).cast::<u16>();
    put_wide(out, n, path.units());
    out
}

// Only accept messages from this program, including its other processes.
fn editor_window(h: *mut c_void) -> bool {
    const QUERY_LIMITED_INFORMATION: u32 = 4096;
    const EQUAL: i32 = 2;
    let mut pid = 0;
    // SAFETY: Windows validates the window and process IDs. Each buffer is
    // passed with its own length, and the process handle closes on return.
    unsafe {
        if h.is_null() || GetWindowThreadProcessId(h, &mut pid) == 0 || pid == 0 {
            return false;
        }
        if pid == GetCurrentProcessId() {
            return true;
        }
        let process = OpenProcess(QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let process = OwnedHandle::from_raw_handle(process);
        let mut mine = vec![0u16; DRAWING_PATH_UNITS];
        let mut other = vec![0u16; DRAWING_PATH_UNITS];
        let capacity = DRAWING_PATH_UNITS as u32;
        let mut len = capacity;
        let n = GetModuleFileNameW(null_mut(), mine.as_mut_ptr(), capacity);
        let handle = process.as_raw_handle();
        n != 0
            && n < capacity
            && QueryFullProcessImageNameW(handle, 0, other.as_mut_ptr(), &mut len) != 0
            && len <= capacity
            && CompareStringOrdinal(
                mine.as_mut_ptr(),
                n as i32,
                other.as_mut_ptr(),
                len as i32,
                1,
            ) == EQUAL
    }
}

// Decode bytes because another process does not promise any alignment.
fn request_text(bytes: &[u8]) -> Option<Vec<u16>> {
    if bytes.len() % 2 != 0 || bytes.len() > DRAWING_PATH_UNITS * 2 {
        return None;
    }
    let mut text: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_ne_bytes([pair[0], pair[1]]))
        .collect();
    (text.pop() == Some(0) && !text.contains(&0)).then_some(text)
}

// An empty request only brings the running editor forward.
fn queue_drawing(pending: &mut VecDeque<DrawingPath>, file: &[u16]) -> bool {
    if file.is_empty() {
        return true;
    }
    if !drawing_path(file) || !matches!(file, [_, 58, 92, ..] | [92, 92, ..]) {
        return false;
    }
    if pending.iter().any(|path| same_text(path.units(), file)) {
        return true;
    }
    if pending.len() >= PENDING_LIMIT {
        return false;
    }
    let Some(path) = DrawingPath::new(file) else {
        return false;
    };
    pending.push_back(path);
    true
}

#[no_mangle]
pub unsafe extern "C" fn request_drawing(
    sender: *mut c_void,
    request: *mut tagCOPYDATASTRUCT,
) -> bool {
    if request.is_null() {
        return false;
    }
    let request = *request;
    let bytes = request.cbData as usize;
    if request.dwData != OPEN_DRAWING
        || request.lpData.is_null()
        || bytes > DRAWING_PATH_UNITS * 2
        || !editor_window(sender)
    {
        return false;
    }
    // WM_COPYDATA keeps cbData bytes readable while the message is handled.
    request_text(std::slice::from_raw_parts(request.lpData.cast(), bytes))
        .is_some_and(|file| queue_drawing(&mut lock(&PENDING), &file))
}

struct MessageWindow(*mut c_void);

impl MessageWindow {
    fn new() -> Option<Self> {
        const MESSAGE_ONLY: isize = -3;
        // SAFETY: an invisible window of a system class, without any context.
        let h = unsafe {
            CreateWindowExW(
                0,
                wide_ptr!("STATIC"),
                wide_ptr!(""),
                0,
                0,
                0,
                0,
                0,
                MESSAGE_ONLY as *mut c_void,
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        };
        (!h.is_null()).then_some(Self(h))
    }
}

impl Drop for MessageWindow {
    fn drop(&mut self) {
        // SAFETY: created on this thread and destroyed once.
        unsafe { DestroyWindow(self.0) };
    }
}

#[no_mangle]
pub unsafe extern "C" fn forward_drawing(peer: *mut c_void, path: *mut u16) -> bool {
    const COPY_DATA: u32 = 74;
    const BLOCK_ABORT_IF_HUNG: u32 = 2 | 1;
    if !editor_window(peer) || path.is_null() {
        return false;
    }
    let n = wide_units(path).len();
    if n >= DRAWING_PATH_UNITS {
        return false;
    }
    let Some(sender) = MessageWindow::new() else {
        return false;
    };
    let mut request = tagCOPYDATASTRUCT {
        dwData: OPEN_DRAWING,
        cbData: ((n + 1) * size_of::<u16>()) as u32,
        lpData: path.cast(),
    };
    let mut accepted = 0;
    let ok = SendMessageTimeoutW(
        peer,
        COPY_DATA,
        sender.0 as u64,
        &raw mut request as i64,
        BLOCK_ABORT_IF_HUNG,
        10_000,
        &mut accepted,
    ) != 0
        && accepted != 0;
    std::mem::drop(sender);
    if ok {
        // Wake the other editor's message loop so it opens the drawing.
        PostMessageW(peer, 0, 0, 0);
    }
    ok
}

// SAFETY: out must be the address of a window handle.
unsafe extern "C" fn find_editor(h: *mut c_void, out: i64) -> i32 {
    let mut name = [0u16; 80];
    let n = GetClassNameW(h, name.as_mut_ptr(), name.len() as i32);
    let class = name.get(..n.max(0) as usize).unwrap_or_default();
    if class.iter().copied().eq("OpenArchitect".encode_utf16()) && editor_window(h) {
        (out as *mut *mut c_void).write(h);
        return 0;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn running_editor() -> *mut c_void {
    let mut peer: *mut c_void = null_mut();
    EnumWindows(find_editor, &raw mut peer as i64);
    peer
}

// Restore a window only where its title bar remains easy to reach.
fn placement(x: f64, y: f64, w: f64, h: f64, monitors: &[tagRECT]) -> Option<tagRECT> {
    if !(x + y + w + h).is_finite()
        || x.abs() > 1e6
        || y.abs() > 1e6
        || w < f64::from(MIN_DESKTOP_WIDTH)
        || h < f64::from(MIN_DESKTOP_HEIGHT)
        || w > 65536.0
        || h > 65536.0
    {
        return None;
    }
    let visible = monitors.iter().any(|r| {
        (x + w).min(f64::from(r.right)) - x.max(f64::from(r.left)) >= 120.0
            && (y + 60.0).min(f64::from(r.bottom)) - y.max(f64::from(r.top)) >= 30.0
    });
    visible.then(|| tagRECT {
        left: x.round() as i32,
        top: y.round() as i32,
        right: (x + w).round() as i32,
        bottom: (y + h).round() as i32,
    })
}

#[no_mangle]
pub unsafe extern "C" fn window_placement(
    entry: *mut Json,
    monitors: *mut tagRECT,
    n: i32,
    out: *mut tagRECT,
) -> bool {
    let monitors: &[tagRECT] = if monitors.is_null() || n <= 0 {
        &[]
    } else {
        std::slice::from_raw_parts(monitors, n as usize)
    };
    let found = placement(
        number(entry, key(c"x"), f64::NAN),
        number(entry, key(c"y"), f64::NAN),
        num(entry, key(c"width")),
        num(entry, key(c"height")),
        monitors,
    );
    if let Some(r) = found {
        out.write(r);
    }
    found.is_some()
}

fn scale(value: i32, dpi: i32, base: i32) -> i32 {
    MulDiv(value, dpi, base)
}

// Preserve the requested size across scale changes, while fitting the window
// on the available work area when the original display is no longer present.
#[no_mangle]
pub extern "C" fn desktop_bounds(saved: tagRECT, old_dpi: i32, dpi: i32, work: tagRECT) -> tagRECT {
    let w = scale(saved.right - saved.left, dpi, old_dpi)
        .max(scale(MIN_DESKTOP_WIDTH, dpi, 96))
        .min(work.right - work.left);
    let h = scale(saved.bottom - saved.top, dpi, old_dpi)
        .max(scale(MIN_DESKTOP_HEIGHT, dpi, 96))
        .min(work.bottom - work.top);
    let left = saved.left.max(work.left).min(work.right - w);
    let top = saved.top.max(work.top).min(work.bottom - h);
    tagRECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

#[no_mangle]
pub unsafe extern "C" fn recovery_init(local: *mut u16, roaming: *mut u16) {
    recovery_close(false);
    set_folders(wide_units(local), wide_units(roaming));
}

fn set_folders(local: &[u16], roaming: &[u16]) {
    let inside = |dir: &[u16], leaf: &str| {
        (dir.len() < 630)
            .then(|| join(dir, &utf16_text(leaf)))
            .flatten()
    };
    let base = inside(local, "OpenArchitect-Archives");
    let units = base.as_ref().map_or(&[][..], Wide::units);
    // The path and its terminator always fit, because join checks the length.
    for (slot, c) in ROOT.iter().zip(units.iter().copied().chain([0])) {
        slot.store(c, Ordering::Relaxed);
    }
    *lock(&FOLDERS) = Folders {
        autos: join(units, &utf16_text("AutoSave")),
        legacy_file: inside(local, "OpenArchitect-recovery.house"),
        legacy: [
            inside(roaming, "Open Architect\\Archives\\AutoSave"),
            inside(roaming, "Open 3D House Designer\\Archives\\AutoSave"),
        ],
    };
}

fn archive_folder() -> Option<Wide> {
    let units: Vec<u16> = ROOT
        .iter()
        .map(|slot| slot.load(Ordering::Relaxed))
        .take_while(|&c| c != 0)
        .collect();
    (!units.is_empty()).then(|| Wide::new(&units))
}

#[no_mangle]
pub extern "C" fn archive_root() -> *mut u16 {
    ROOT.as_ptr().cast::<u16>().cast_mut()
}

// Folder names written by earlier versions contain this digest. It only tells
// paths apart and is not used for security.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());

    let mut state = [
        0x6745_2301u32,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    for block in message.chunks_exact(64) {
        let mut words = [0u32; 80];
        for (word, b) in words.iter_mut().zip(block.chunks_exact(4)) {
            *word = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..80 {
            words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (i, word) in words.into_iter().enumerate() {
            let (mix, round) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5a82_7999),
                1 => (b ^ c ^ d, 0x6ed9_eba1),
                2 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6u32),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(mix)
                .wrapping_add(e)
                .wrapping_add(round)
                .wrapping_add(word);
            (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
        }
        for (sum, value) in state.iter_mut().zip([a, b, c, d, e]) {
            *sum = sum.wrapping_add(value);
        }
    }
    let mut digest = [0; 20];
    for (out, word) in digest.chunks_exact_mut(4).zip(state) {
        out.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

// Keep the archive suffix stable for plans with identical names in
// different folders.
fn path_tag(path: &[u16]) -> Option<String> {
    let mut full = full_path(path)?;
    // Keep the Windows case mapping, which existing folder names rely on.
    // SAFETY: the API changes exactly the units which this slice holds.
    unsafe { CharLowerBuffW(full.as_mut_ptr(), full.len() as u32) };
    let digest = sha1(String::from_utf16(&full).ok()?.as_bytes());
    Some(digest[..4].iter().map(|b| format!("{b:02x}")).collect())
}

// At most 60 ASCII characters, with one underscore per unsupported run.
fn safe_name(name: &[u16]) -> String {
    let mut out = String::new();
    let mut bad = false;
    for &c in name {
        if out.len() == 60 {
            break;
        }
        let ch = u8::try_from(c)
            .ok()
            .filter(|b| b.is_ascii_alphanumeric() || b"_ .()-".contains(b));
        match ch {
            Some(b) => out.push(char::from(b)),
            None if !bad => out.push('_'),
            None => {}
        }
        bad = ch.is_none();
    }
    if out.is_empty() {
        out.push_str("Plan");
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum ArchiveMode {
    Off,
    Latest,
    Daily,
    Hourly,
}

fn archive_mode() -> ArchiveMode {
    // SAFETY: preferences are null or a live tree owned by the editor.
    let mode = unsafe { json_text(app().prefs.get(), c"autoArchive") };
    match mode.to_bytes() {
        b"off" => ArchiveMode::Off,
        b"daily" => ArchiveMode::Daily,
        b"hourly" => ArchiveMode::Hourly,
        _ => ArchiveMode::Latest,
    }
}

fn local_time() -> _SYSTEMTIME {
    let mut now = _SYSTEMTIME::default();
    // SAFETY: the call only fills in this structure.
    unsafe { GetLocalTime(&mut now) };
    now
}

fn archive_name(stem: &[u16], extension: &[u16], mode: ArchiveMode, t: _SYSTEMTIME) -> Vec<u16> {
    let tail = match mode {
        ArchiveMode::Hourly => format!("_{}_{}_{}_{}", t.wYear, t.wMonth, t.wDay, t.wHour),
        ArchiveMode::Daily => format!("_{}_{}_{}", t.wYear, t.wMonth, t.wDay),
        _ => String::new(),
    };
    [stem, &utf16_text(&tail), extension].concat()
}

// The archive folder and file for a plan saved at the given time.
fn archive_location(path: &[u16], stamp: Option<_SYSTEMTIME>) -> Option<(Wide, Wide)> {
    let base = archive_folder()?;
    if !target_allowed(path) {
        return None;
    }
    let name = path_leaf(path);
    if name.len() > 255 {
        return None;
    }
    let default_extension = utf16_text(".house");
    let (stem, extension) = match name.iter().rposition(|&c| c == 46) {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, default_extension.as_slice()),
    };
    let group = format!("{}_{}", safe_name(stem), path_tag(path)?);
    let dir = join(base.units(), &utf16_text(&group))?;
    let leaf = archive_name(
        stem,
        extension,
        archive_mode(),
        stamp.unwrap_or_else(local_time),
    );
    if leaf.len() > 255 {
        return None;
    }
    let file = join(dir.units(), &leaf)?;
    Some((dir, file))
}

#[no_mangle]
pub unsafe extern "C" fn archive_paths(
    path: *mut u16,
    stamp: *mut _SYSTEMTIME,
    dir: *mut u16,
    file: *mut u16,
) -> bool {
    let Some((group, copy)) = archive_location(wide_units(path), stamp.as_ref().copied()) else {
        return false;
    };
    put_wide(dir, FOLDER_UNITS, group.units()) && put_wide(file, FOLDER_UNITS, copy.units())
}

/// One file in the program's own archive index.
struct Row {
    // Existing rows are immutable. Preserve additional fields from other
    // versions when pruning or adding a backup to this bounded index.
    original: Option<Tree>,
    group: CString,
    name: CString,
    bytes: f64,
    time: f64,
    dated: bool,
}

impl Row {
    // SAFETY: item must be null or a live node.
    unsafe fn read(item: *mut Json) -> Self {
        Self {
            original: Tree::from_raw(copy(item)),
            group: json_text(item, c"group"),
            name: json_text(item, c"name"),
            bytes: num(item, key(c"bytes")),
            time: num(item, key(c"time")),
            dated: flag(item, key(c"dated")),
        }
    }

    // SAFETY: rows must be a live, editable array.
    unsafe fn write(&self, rows: *mut Json) {
        if let Some(original) = &self.original {
            push(rows, copy(original.0));
            return;
        }
        let item = push(rows, node(OBJECT));
        setstr(item, key(c"group"), self.group.as_ptr().cast_mut());
        setstr(item, key(c"name"), self.name.as_ptr().cast_mut());
        setnum(item, key(c"bytes"), self.bytes);
        setnum(item, key(c"time"), self.time);
        setbool(item, key(c"dated"), self.dated);
    }

    // Reject anything which could lead outside the archive folder.
    fn components(&self) -> Option<(Vec<u16>, Vec<u16>)> {
        let group = utf16_text(self.group.to_str().ok()?);
        let name = utf16_text(self.name.to_str().ok()?);
        let tag = group.len().checked_sub(9).filter(|&i| i > 0)?;
        let tagged = group[tag] == 95
            && group[tag + 1..]
                .iter()
                .all(|c| matches!(c, 48..=57 | 97..=102));
        let separator = |c: &u16| matches!(c, 47 | 58 | 92);
        (tagged
            && group.len() < 80
            && (1..256).contains(&name.len())
            && !group.iter().any(separator)
            && !name.iter().any(separator)
            && !matches!(name.as_slice(), [46] | [46, 46]))
        .then_some((group, name))
    }

    // Only files in the program's own index whose size and last-write time
    // still match are eligible for automatic deletion.
    fn locate(&self) -> Option<(Wide, Wide)> {
        let (group, name) = self.components()?;
        let dir = join(archive_folder()?.units(), &group)?;
        if !folder(&dir, false) {
            return None;
        }
        let file = join(dir.units(), &name)?;
        let info = file_info(&file).ok()?;
        (plain(info.dwFileAttributes)
            && info.nFileSizeHigh == 0
            && f64::from(info.nFileSizeLow) == self.bytes
            && milliseconds(info.ftLastWriteTime) == clamp(self.time, 0.0, 1e16) as u64)
            .then_some((dir, file))
    }
}

fn write_index(path: &Wide, rows: &[Row]) -> bool {
    let index = Tree::array();
    for row in rows {
        // SAFETY: this tree is an editable array.
        unsafe { row.write(index.0) };
    }
    // SAFETY: encode returns null or terminated text from the CRT, which is
    // borrowed until the save finishes and then released once.
    unsafe {
        let raw = encode(index.0);
        if raw.is_null() {
            return false;
        }
        let data = CStr::from_ptr(raw);
        let ok = data.count_bytes() as u64 <= INDEX_BYTES && save(path, data);
        free(raw.cast());
        ok
    }
}

// A missing index starts empty. Never replace one which cannot be read.
fn read_index(path: &Wide) -> Option<Vec<Row>> {
    let info = match file_info(path) {
        Ok(info) => info,
        Err(error) => return not_found(&error).then(Vec::new),
    };
    if !plain(info.dwFileAttributes)
        || info.nFileSizeHigh != 0
        || u64::from(info.nFileSizeLow) > INDEX_BYTES
    {
        return None;
    }
    // SAFETY: read_plan returns null or a new tree, and each item lives as
    // long as that tree.
    unsafe {
        let index = Tree::from_raw(read_plan(path.as_ptr()))?;
        let items = index.items();
        ((*index.0).kind == ARRAY && items.len() <= ARCHIVE_FILES + 1)
            .then(|| items.iter().map(|&item| Row::read(item)).collect())
    }
}

struct Pruned {
    within_limits: bool,
    full: bool,
}

// The last row is the newest backup, which is never removed.
fn prune_archives(rows: &mut Vec<Row>, limit: usize) -> Pruned {
    let Some(latest) = rows.pop() else {
        return Pruned {
            within_limits: true,
            full: false,
        };
    };
    rows.retain(|row| {
        (row.group != latest.group || row.name != latest.name) && row.locate().is_some()
    });
    let counted = |row: &Row| row.dated && row.group == latest.group;
    let mut dated = rows.iter().filter(|row| counted(row)).count() + usize::from(latest.dated);
    let mut bytes = rows.iter().map(|row| row.bytes as u64).sum::<u64>() + latest.bytes as u64;
    let full = latest.dated && dated >= limit;

    let mut i = 0;
    while i < rows.len() {
        let same = counted(&rows[i]);
        if (same && dated > limit) || rows.len() + 1 > ARCHIVE_FILES || bytes > ARCHIVE_BYTES {
            if let Some((dir, file)) = rows[i].locate() {
                if delete_file(&file) {
                    bytes -= rows[i].bytes as u64;
                    dated -= usize::from(same);
                    rows.remove(i);
                    remove_if_empty(&dir);
                    continue;
                }
            }
        }
        i += 1;
    }
    rows.push(latest);
    Pruned {
        within_limits: rows.len() <= ARCHIVE_FILES && bytes <= ARCHIVE_BYTES && dated <= limit,
        full,
    }
}

// A backup problem must never prevent the plan itself from being saved.
fn save_only(path: &Wide, data: &CStr) -> i32 {
    if save(path, data) {
        SAVE_NO_ARCHIVE
    } else {
        SAVE_ERROR
    }
}

// Copy the old plan first, then save, and only then publish the copy. Returns
// nothing, without saving, if this file cannot be backed up.
fn backup(
    base: &Wide,
    path: &Wide,
    data: &CStr,
    stamp: Option<_SYSTEMTIME>,
    size: u32,
) -> Option<i32> {
    let (dir, file) = archive_location(path.units(), stamp)?;
    if !folder(&dir, true) {
        return None;
    }
    let index_path = join(base.units(), &utf16_text("archives.json"))?;
    let staging = join(base.units(), &utf16_text(".open-architect-archive.tmp"))?;
    if same_text(file.units(), path.units()) {
        return None;
    }
    let index = read_index(&index_path);
    if plain_file(&staging) {
        delete_file(&staging);
    }
    // Only replace an existing backup which this index still recognizes.
    let mut mine = attributes(&file).is_err();
    let prepared = index.and_then(|mut rows| {
        rows.retain(|row| {
            let known = row.locate();
            mine |= known
                .as_ref()
                .is_some_and(|(_, known)| same_text(known.units(), file.units()));
            known.is_some()
        });
        let name = c_text(path_leaf(file.units()))?;
        let group = c_text(path_leaf(dir.units()))?;
        (mine && copy_new(path, &staging)).then_some((rows, name, group))
    });
    let Some((mut rows, name, group)) = prepared else {
        remove_if_empty(&dir);
        return None;
    };
    let dated = matches!(archive_mode(), ArchiveMode::Daily | ArchiveMode::Hourly);
    // SAFETY: preferences are null or a live tree owned by the editor.
    let limit = unsafe { number(app().prefs.get(), key(c"autoArchiveMax"), 30.0) };
    let limit = clamp(limit, 1.0, 999.0) as usize;

    let mut result = SAVE_ERROR;
    if save(path, data) {
        result = SAVE_NO_ARCHIVE;
        let copied = file_info(&staging)
            .ok()
            .filter(|info| info.nFileSizeHigh == 0 && info.nFileSizeLow == size);
        if let Some(info) = copied {
            if rows.len() > ARCHIVE_FILES {
                prune_archives(&mut rows, limit);
            }
            rows.push(Row {
                original: None,
                group,
                name,
                bytes: f64::from(size),
                time: milliseconds(info.ftLastWriteTime) as f64,
                dated,
            });
            if rows.len() <= ARCHIVE_FILES + 1
                && write_index(&index_path, &rows)
                && replace_file(&staging, &file)
            {
                let pruned = prune_archives(&mut rows, limit);
                if write_index(&index_path, &rows) && pruned.within_limits {
                    result = if pruned.full {
                        SAVE_ARCHIVE_FULL
                    } else {
                        SAVE_COMPLETE
                    };
                }
            } else {
                rows.pop();
                write_index(&index_path, &rows);
            }
        }
    }
    delete_file(&staging);
    remove_if_empty(&dir);
    Some(result)
}

// Hold the lock through the save, even when no backup turns out possible.
fn save_locked(path: &Wide, data: &CStr, stamp: Option<_SYSTEMTIME>, size: u32) -> Option<i32> {
    let base = archive_folder().filter(|base| folder(base, true))?;
    let _guard = exclusive(&join(base.units(), &utf16_text(".archives.lock"))?)?;
    Some(backup(&base, path, data, stamp, size).unwrap_or_else(|| save_only(path, data)))
}

/// # Safety
/// On the editor thread lend terminated input strings and, if supplied,
/// a readable timestamp. The archive code does not retain any of them.
#[no_mangle]
pub unsafe extern "C" fn save_with_archive(
    path: *mut u16,
    data: *mut i8,
    stamp: *mut _SYSTEMTIME,
) -> i32 {
    if data.is_null() || !editor_available() {
        return SAVE_ERROR;
    }
    let Some(target) = (unsafe { DrawingPath::from_native(path) }) else {
        return SAVE_ERROR;
    };
    // SAFETY: both remaining inputs are read only for this operation.
    let (bytes, time) = unsafe { (CStr::from_ptr(data), stamp.as_ref().copied()) };
    save_archive(&target, bytes, time)
}

pub(crate) fn save_archive(target: &DrawingPath, data: &CStr, stamp: Option<_SYSTEMTIME>) -> i32 {
    if !target.allowed_target() || data.count_bytes() as u64 > PLAN_BYTES || !editor_available() {
        return SAVE_ERROR;
    }
    let path = &target.0;
    let previous = file_info(path)
        .ok()
        .filter(|_| archive_mode() != ArchiveMode::Off);
    let Some(info) = previous else {
        // No backup is needed for a new file, or wanted with archives off.
        return if save(path, data) {
            SAVE_COMPLETE
        } else {
            SAVE_ERROR
        };
    };
    let usable = plain(info.dwFileAttributes)
        && info.nFileSizeHigh == 0
        && u64::from(info.nFileSizeLow) <= PLAN_BYTES;
    usable
        .then(|| save_locked(path, data, stamp, info.nFileSizeLow))
        .flatten()
        .unwrap_or_else(|| save_only(path, data))
}

fn live_path(path: &Wide) -> Wide {
    Wide::new(&[path.units(), &utf16_text(".live")].concat())
}

// Reserve a recovery copy so another editor neither opens nor removes it.
fn claim(path: &Wide) -> Option<OwnedHandle> {
    (path.units().len() < FOLDER_UNITS)
        .then(|| exclusive(&live_path(path)))
        .flatten()
}

fn live_copy(path: &Wide) -> bool {
    if recovery_path().is_some_and(|mine| same_text(path.units(), mine.units())) {
        return true;
    }
    match attributes(&live_path(path)) {
        Ok(_) => true,
        Err(error) => !not_found(&error),
    }
}

// doc-<32 hex digits>_<plan name>_auto_save.house
fn recovery_name(name: &[u16]) -> bool {
    name.len() > 37 + AUTO_SAVE.len()
        && name[..4].iter().copied().eq("doc-".encode_utf16())
        && name[4..36]
            .iter()
            .all(|&c| u8::try_from(c).is_ok_and(|b| b.is_ascii_hexdigit()))
        && name[36] == 95
        && has_suffix(name, AUTO_SAVE)
}

struct Recovery {
    path: Wide,
    file: CString,
    label: CString,
    hint: CString,
    bytes: u32,
    time: u64,
    modified: u64,
    owned: bool,
    live: bool,
}

impl Recovery {
    // A replacement at the same path should be offered again. Store only a
    // compact identifier in preferences, never the plan or its full path.
    fn ignore_id(&self) -> u64 {
        let path = fnv64(14695981039346656037, self.file.as_bytes().iter().copied());
        fnv64(path, [self.modified, u64::from(self.bytes)])
    }

    fn unchanged(&self) -> bool {
        recovery_entry(self.path.clone(), self.owned, false)
            .is_some_and(|now| now.modified == self.modified && now.bytes == self.bytes)
    }
}

const IGNORED: &CStr = c"ignoredRecoveries";

fn ignored_recoveries(prefs: PlanRef<'_>, found: &[Recovery]) -> BTreeSet<u64> {
    let mut ids: BTreeSet<_> = prefs
        .field(IGNORED)
        .children()
        .take(LIST_LIMIT)
        .filter_map(|row| u64::from_str_radix(row.as_text().to_str().ok()?, 16).ok())
        .collect();
    if !ids.is_empty() {
        let current: BTreeSet<_> = found.iter().map(Recovery::ignore_id).collect();
        ids.retain(|id| current.contains(id));
    }
    ids
}

// Prune stale entries on every change. At most LIST_LIMIT 16-digit IDs
// survive, even when users rotate through many different drawings.
fn save_ignored(mut prefs: PlanEdit<'_>, ids: &BTreeSet<u64>) -> bool {
    let mut list = json::Owned::empty_array();
    for id in ids {
        let text = CString::new(format!("{id:016x}")).unwrap();
        list.edit().append_owned(json::Owned::text(&text));
    }
    let Some(mut draft) = prefs.view().duplicate() else {
        return false;
    };
    draft.edit().copy_value(IGNORED, list.view());
    if !persist_preferences(draft.view()) {
        return false;
    }
    prefs.replace(IGNORED, list);
    true
}

fn local_date(mut time: _FILETIME) -> Option<_SYSTEMTIME> {
    let mut local = _FILETIME::default();
    let mut date = _SYSTEMTIME::default();
    // SAFETY: each call reads and writes these local structures.
    let ok = unsafe {
        FileTimeToLocalFileTime(&mut time, &mut local) != 0
            && FileTimeToSystemTime(&mut local, &mut date) != 0
    };
    ok.then_some(date)
}

fn recovery_entry(path: Wide, owned: bool, live: bool) -> Option<Recovery> {
    let info = file_info(&path).ok()?;
    let bytes = info.nFileSizeLow;
    if !plain(info.dwFileAttributes)
        || info.nFileSizeHigh != 0
        || bytes == 0
        || u64::from(bytes) > PLAN_BYTES
    {
        return None;
    }
    let date = local_date(info.ftLastWriteTime)?;
    let leaf = path_leaf(path.units());
    if leaf.len() >= 256 {
        return None;
    }
    let mut name = if owned { leaf.get(37..)? } else { leaf };
    if has_suffix(name, AUTO_SAVE) {
        name = &name[..name.len() - AUTO_SAVE.len()];
    }
    let title = String::from_utf16(name).ok()?;
    let file = String::from_utf16(path.units()).ok()?;
    let label = format!(
        "{:04}-{:02}-{:02}  {:02}:{:02}    {title}",
        date.wYear, date.wMonth, date.wDay, date.wHour, date.wMinute
    );
    let hint = format!("{file}    ({:.1} KB)", f64::from(bytes) / 1024.0);
    Some(Recovery {
        file: CString::new(file).ok()?,
        label: CString::new(label).ok()?,
        hint: CString::new(hint).ok()?,
        bytes,
        time: milliseconds(info.ftLastWriteTime),
        modified: (u64::from(info.ftLastWriteTime.dwHighDateTime) << 32)
            | u64::from(info.ftLastWriteTime.dwLowDateTime),
        owned,
        live,
        path,
    })
}

fn scan_recoveries(found: &mut Vec<Recovery>, dir: &Wide, owned: bool, include_live: bool) {
    if !folder(dir, false) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(OsString::from_wide(dir.units())) else {
        return;
    };
    for entry in entries.map_while(Result::ok) {
        if found.len() >= LIST_LIMIT {
            return;
        }
        let name: Vec<u16> = entry.file_name().encode_wide().collect();
        if !has_suffix(&name, AUTO_SAVE) || (owned && !recovery_name(&name)) {
            continue;
        }
        // The listing already includes attributes, so this opens no files.
        if !entry
            .metadata()
            .is_ok_and(|info| plain(info.file_attributes()))
        {
            continue;
        }
        let Some(path) = join(dir.units(), &name) else {
            continue;
        };
        let busy = owned && live_copy(&path);
        if !busy || include_live {
            found.extend(recovery_entry(path, owned, busy));
        }
    }
}

fn newest_first(found: &mut [Recovery]) {
    found.sort_unstable_by(|a, b| b.time.cmp(&a.time).then_with(|| a.file.cmp(&b.file)));
}

fn closed_recoveries() -> Vec<Recovery> {
    let (autos, legacy_file, legacy) = {
        let folders = lock(&FOLDERS);
        (
            folders.autos.clone(),
            folders.legacy_file.clone(),
            folders.legacy.clone(),
        )
    };
    let mut found = Vec::new();
    if let Some(dir) = autos {
        scan_recoveries(&mut found, &dir, true, false);
    }
    if found.len() < LIST_LIMIT {
        found.extend(legacy_file.and_then(|path| recovery_entry(path, false, false)));
    }
    for dir in legacy.iter().flatten() {
        scan_recoveries(&mut found, dir, false, false);
    }
    newest_first(&mut found);
    found
}

/// A copy of a drawing that this program made and still keeps.
pub(crate) struct KeptCopy {
    pub(crate) path: DrawingPath,
    pub(crate) label: CString,
    pub(crate) hint: CString,
    pub(crate) recovery: bool,
}

/// The most copies of each kind to offer in one list.
const KEPT_COPIES: usize = 60;

/// Backups of the drawing at `path`, then recovery copies, newest first.
pub(crate) fn kept_copies(path: &DrawingPath) -> Vec<KeptCopy> {
    let mut found = backups_of(path).unwrap_or_default();
    let closed = closed_recoveries().into_iter().take(KEPT_COPIES);
    found.extend(closed.filter_map(|copy| {
        Some(KeptCopy {
            path: DrawingPath::new(copy.path.units())?,
            label: copy.label,
            hint: copy.hint,
            recovery: true,
        })
    }));
    found
}

fn backups_of(path: &DrawingPath) -> Option<Vec<KeptCopy>> {
    let (dir, _) = archive_location(path.units(), None)?;
    let group = path_leaf(dir.units());
    let index = join(archive_folder()?.units(), &utf16_text("archives.json"))?;
    let mut rows = read_index(&index)?;
    rows.retain(|row| row.components().is_some_and(|(owner, _)| same_text(&owner, group)));
    rows.sort_by(|a, b| b.time.total_cmp(&a.time));
    let found = rows.iter().take(KEPT_COPIES).filter_map(|row| {
        let (_, file) = row.locate()?;
        let info = file_info(&file).ok()?;
        let date = local_date(info.ftLastWriteTime)?;
        let label = format!(
            "{:04}-{:02}-{:02}  {:02}:{:02}    {}",
            date.wYear,
            date.wMonth,
            date.wDay,
            date.wHour,
            date.wMinute,
            row.name.to_str().ok()?
        );
        Some(KeptCopy {
            path: DrawingPath::new(file.units())?,
            label: CString::new(label).ok()?,
            hint: CString::new(format!("Backup    ({:.1} KB)", row.bytes / 1024.0)).ok()?,
            recovery: false,
        })
    });
    Some(found.collect())
}

fn recovery_rows(found: &[Recovery]) -> Tree {
    let rows = Tree::array();
    for copy in found {
        // SAFETY: the array is editable, and JSON duplicates every string.
        unsafe {
            let row = list_row(
                rows.0,
                copy.label.as_ptr().cast_mut(),
                copy.hint.as_ptr().cast_mut(),
            );
            setstr(row, key(c"file"), copy.file.as_ptr().cast_mut());
            setnum(row, key(c"bytes"), f64::from(copy.bytes));
            setnum(row, key(c"time"), copy.time as f64);
            setbool(row, key(c"owned"), copy.owned);
            setbool(row, key(c"live"), copy.live);
        }
    }
    rows
}

#[no_mangle]
pub extern "C" fn recovery_list() -> *mut Json {
    recovery_rows(&closed_recoveries()).into_raw()
}

fn trim_recoveries() -> bool {
    let autos = lock(&FOLDERS).autos.clone();
    let mut found = Vec::new();
    if let Some(dir) = autos {
        scan_recoveries(&mut found, &dir, true, true);
    }
    newest_first(&mut found);
    let mut n = found.len();
    let mut bytes: u64 = found.iter().map(|copy| u64::from(copy.bytes)).sum();
    for copy in found.iter().rev() {
        if n <= RECOVERY_FILES && bytes <= RECOVERY_BYTES {
            break;
        }
        if copy.live {
            continue;
        }
        let Some(_guard) = claim(&copy.path) else {
            continue;
        };
        if delete_file(&copy.path) {
            n -= 1;
            bytes -= u64::from(copy.bytes);
        }
    }
    n <= RECOVERY_FILES && bytes <= RECOVERY_BYTES
}

fn recovery_path() -> Option<Wide> {
    let path = Wide::new(&app().recovery.get());
    (!path.units().is_empty()).then_some(path)
}

fn set_recovery_path(path: &[u16]) {
    let mut units = [0; FOLDER_UNITS];
    if path.len() < units.len() {
        units[..path.len()].copy_from_slice(path);
    }
    app().recovery.set(units);
}

fn plan_path() -> Wide {
    Wide::new(&app().path.get())
}

#[no_mangle]
pub unsafe extern "C" fn recovery_close(discard: bool) {
    let guard = lock(&LIVE).take();
    if guard.is_some() && discard {
        if let Some(path) = recovery_path() {
            delete_file(&path);
        }
    }
    std::mem::drop(guard);
    set_recovery_path(&[]);
    app().recovery_revision.set(u64::MAX);
    app().recovery_time.set(GetTickCount64());
}

fn new_recovery() -> bool {
    let mut guid = _GUID::default();
    // SAFETY: the call only fills in this structure.
    if unsafe { CoCreateGuid(&mut guid) } < 0 {
        return false;
    }
    let tail: String = guid.Data4.iter().map(|b| format!("{b:02X}")).collect();
    let current = plan_path();
    let name = if current.units().is_empty() {
        "Untitled".to_owned()
    } else {
        safe_name(path_leaf(current.units()))
    };
    let file = format!(
        "doc-{:08X}{:04X}{:04X}{tail}_{name}{AUTO_SAVE}",
        guid.Data1, guid.Data2, guid.Data3
    );
    let Some(autos) = lock(&FOLDERS).autos.clone() else {
        return false;
    };
    let Some(path) = join(autos.units(), &utf16_text(&file)) else {
        return false;
    };
    let Some(guard) = claim(&path) else {
        return false;
    };
    set_recovery_path(path.units());
    *lock(&LIVE) = Some(guard);
    true
}

#[no_mangle]
pub unsafe extern "C" fn recovery_due(now: u64, blur: bool) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: the editor owns the current preferences for this short read.
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    if !prefs.option(c"autosave", true)
        || !app().doc.get().unsaved()
        || app().spec_edit.get()
        || visiting_specs()
        || app().drag.get() != 0
        || plan().is_null()
        || app()
            .current_revision()
            .is_none_or(|revision| revision == app().recovery_revision.get())
    {
        return false;
    }
    let wait = if blur {
        15_000
    } else {
        let minutes = prefs.number(c"recoveryMinutes", 10.0);
        clamp(minutes, 1.0, 120.0) as u64 * 60_000
    };
    now.checked_sub(app().recovery_time.get())
        .is_some_and(|elapsed| elapsed >= wait)
}

#[no_mangle]
pub unsafe extern "C" fn recovery_update(now: u64, blur: bool) -> bool {
    if !recovery_due(now, blur) {
        return true;
    }
    let autos = lock(&FOLDERS).autos.clone();
    if !archive_folder().is_some_and(|dir| folder(&dir, true))
        || !autos.is_some_and(|dir| folder(&dir, true))
    {
        return false;
    }
    let claimed = lock(&LIVE).is_some();
    if !claimed && !new_recovery() {
        return false;
    }
    let Some(path) = recovery_path() else {
        return false;
    };
    // SAFETY: copy the committed bytes before the first file operation.
    let Some(image) = (unsafe { app().doc.get().committed_drawing() }) else {
        return false;
    };
    if !save(&path, &image.text) || !image.position.active() {
        return false;
    }
    app().recovery_time.set(now);
    app()
        .recovery_revision
        .set(image.position.selected_revision);
    trim_recoveries()
}

#[no_mangle]
pub unsafe extern "C" fn recovery_dialog(startup: bool) -> bool {
    let Some(action) = FileAction::begin() else {
        return false;
    };
    let Some(before) = (unsafe { DocumentMark::capture() }) else {
        return false;
    };
    const YES: i32 = 6;
    let mut initial = true;
    loop {
        let mut found = closed_recoveries();
        let mut ignored = ignored_recoveries(PlanRef::from_raw(app().prefs.get()), &found);
        if startup {
            found.retain(|copy| !ignored.contains(&copy.ignore_id()));
        }
        if found.is_empty() {
            if !startup && initial {
                notice(wide_ptr!(
                    "There are no recovery copies from closed sessions."
                ));
            }
            return false;
        }
        let rows = recovery_rows(&found);
        initial = false;
        let (n, button) = ChoicePrompt::read(
            wide_str!("Recover Auto Save"),
            PlanRef::from_raw(rows.0),
            0,
            wide_str!("Review"),
        )
        .show_actions(null_mut(), Some([wide_str!("Ignore"), wide_str!("Delete")]));
        std::mem::drop(rows);
        if !unsafe { before.current() } {
            return false;
        }
        let Some(copy) = usize::try_from(n).ok().and_then(|n| found.get(n)) else {
            return false;
        };
        let guard = if copy.owned { claim(&copy.path) } else { None };
        if guard.is_some() != copy.owned || !copy.unchanged() {
            std::mem::drop(guard);
            notice(wide_ptr!(
                "This recovery copy has changed, is in use or is no longer available."
            ));
            return false;
        }
        match button {
            ChoiceButton::Left => {
                if ignored.insert(copy.ignore_id())
                    && !save_ignored(PlanEdit::from_raw(app().prefs.get()), &ignored)
                {
                    notice(wide_ptr!("HomeCraft could not save your choice. The recovery copy is still available."));
                    return false;
                }
                if startup {
                    continue;
                }
                return false;
            }
            ChoiceButton::Right => {
                let mut message: Vec<_> = format!(
                    "Permanently delete this recovery copy?\n\n{}\0",
                    copy.file.to_string_lossy()
                )
                .encode_utf16()
                .collect();
                let answer = native_prompt(
                    app().main.get(),
                    message.as_mut_ptr(),
                    wide_ptr!("Recover Auto Save"),
                    48 | 4 | 256,
                );
                if !before.current() {
                    return false;
                }
                if answer == YES {
                    if !copy.unchanged() {
                        notice(wide_ptr!("The recovery copy changed or is no longer available. Nothing was deleted."));
                    } else if !delete_file(&copy.path) {
                        notice(wide_ptr!("Windows could not remove the recovery copy."));
                    }
                }
                continue;
            }
            ChoiceButton::Primary => {}
        }
        if copy.owned
            && native_prompt(
                app().main.get(),
                wide_ptr!("Open this copy as an unsaved plan?"),
                wide_ptr!("Recover Auto Save"),
                32 | 4,
            ) != YES
        {
            return false;
        }
        if !before.current() || !copy.unchanged() {
            return false;
        }
        // Hold the recovery file claim while the current plan's save
        // prompt runs. Transfer it only after installing the copy.
        let drawing = read_json_file(copy.path.units());
        let restored = unsafe { action.install(drawing, &DrawingPath::default(), true) };
        if restored && copy.owned {
            *lock(&LIVE) = guard;
            set_recovery_path(copy.path.units());
            if let Some(revision) = app().current_revision() {
                app().recovery_revision.set(revision);
            }
        }
        return restored;
    }
}

#[no_mangle]
pub unsafe extern "C" fn manage_archives() {
    let current = archive_location(plan_path().units(), None)
        .map(|(dir, _)| dir)
        .filter(|dir| folder(dir, false));
    let opened = archive_folder()
        .filter(|base| folder(base, true))
        .is_some_and(|base| native_folder(app().main.get(), current.unwrap_or(base).as_ptr()));
    if !opened {
        notice(wide_ptr!("Windows could not open the archive folder."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str) -> Vec<u16> {
        utf16_text(text)
    }

    fn row(group: &str, name: &str) -> Row {
        Row {
            original: None,
            group: CString::new(group).unwrap(),
            name: CString::new(name).unwrap(),
            bytes: 1.0,
            time: 1.0,
            dated: false,
        }
    }

    #[test]
    fn preserve_unrecognized_archive_fields() {
        let source = Tree::array();
        let rewritten = Tree::array();
        // SAFETY: both arrays own all their nodes. The copy in Row outlives the input.
        unsafe {
            let item = push(source.0, node(OBJECT));
            setstr(item, key(c"group"), key(c"one_00000001"));
            setnum(item, key(c"futureField"), 123.0);
            let row = Row::read(item);
            std::mem::drop(source);
            row.write(rewritten.0);
            assert_eq!(num(rewritten.items()[0], key(c"futureField")), 123.0);
        }
    }

    #[test]
    fn never_save_over_imports_or_alternate_streams() {
        for path in ["C:\\a.house", "preserve.plan.house", "plan", "x/y.json"] {
            assert!(target_allowed(&w(path)), "{path}");
        }
        for path in [
            "",
            "C:\\folder\\",
            "a.PLAN",
            "a.plan.. ",
            "a.plan:stream",
            "b:c",
            "...",
        ] {
            assert!(!target_allowed(&w(path)), "{path}");
        }
        assert!(!target_allowed(&vec![97; 32_731]));
    }

    #[test]
    fn digests_match_the_published_vectors() {
        let hex =
            |data: &[u8]| -> String { sha1(data).iter().map(|b| format!("{b:02x}")).collect() };
        assert_eq!(hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        // The length no longer fits in the first block.
        assert_eq!(
            hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        assert_eq!(
            hex(&[b'a'; 1_000_000]),
            "34aa973cd4c4daa4f61eeb2bdbad27316534016f"
        );
    }

    #[test]
    fn archive_names_stay_portable_and_bounded() {
        assert_eq!(safe_name(&w("Jones (2) - v1.5")), "Jones (2) - v1.5");
        assert_eq!(safe_name(&w("a\u{e9}\u{1f3e0}&b")), "a_b");
        assert_eq!(safe_name(&[]), "Plan");
        assert_eq!(safe_name(&vec![120; 200]).len(), 60);
        let t = _SYSTEMTIME {
            wYear: 2026,
            wMonth: 1,
            wDay: 15,
            wHour: 13,
            ..Default::default()
        };
        let name = |mode| archive_name(&w("Jones"), &w(".house"), mode, t);
        assert_eq!(name(ArchiveMode::Latest), w("Jones.house"));
        assert_eq!(name(ArchiveMode::Daily), w("Jones_2026_1_15.house"));
        assert_eq!(name(ArchiveMode::Hourly), w("Jones_2026_1_15_13.house"));
        assert!(join(&vec![97; 1000], &vec![98; 22]).is_some());
        assert!(join(&vec![97; 1000], &vec![98; 23]).is_none());
        assert!(join(&[], &[98]).is_none());
    }

    #[test]
    fn index_rows_cannot_leave_the_archive_folder() {
        assert!(row("Jones_0123abcd", "Jones.house").components().is_some());
        for (group, name) in [
            ("_0123abcd", "a.house"),
            ("Jones_0123ABCD", "a.house"),
            ("Jones-0123abcd", "a.house"),
            ("..\\x_0123abcd", "a.house"),
            ("C:x_0123abcd", "a.house"),
            ("", "a.house"),
            ("Jones_0123abcd", ""),
            ("Jones_0123abcd", "."),
            ("Jones_0123abcd", ".."),
            ("Jones_0123abcd", "../a.house"),
            ("Jones_0123abcd", "a.house:stream"),
        ] {
            assert!(row(group, name).components().is_none(), "{group} {name}");
        }
        let long = "x".repeat(256);
        assert!(row("Jones_0123abcd", &long).components().is_none());
        assert!(row(&format!("{long}_0123abcd"), "a").components().is_none());
    }

    #[test]
    fn recovery_names_need_the_complete_pattern() {
        let id = "0123456789abcdefABCDEF0123456789";
        assert!(recovery_name(&w(&format!("doc-{id}_A_auto_save.house"))));
        assert!(recovery_name(&w(&format!("doc-{id}_A_AUTO_SAVE.HOUSE"))));
        assert!(!recovery_name(&w(&format!("doc-{id}_auto_save.house"))));
        assert!(!recovery_name(&w(&format!("doc-{id}__auto_save.hous"))));
        assert!(!recovery_name(&w(&format!("DOC-{id}_A_auto_save.house"))));
        assert!(!recovery_name(&w(&format!("doc-{id}0_A_auto_save.house"))));
        assert!(!recovery_name(&w("doc-")));
    }

    #[test]
    fn open_requests_are_checked_before_queueing() {
        let bytes =
            |text: &[u16]| -> Vec<u8> { text.iter().flat_map(|c| c.to_ne_bytes()).collect() };
        let valid = bytes(&w("C:\\a.house\0"));
        assert_eq!(request_text(&valid), Some(w("C:\\a.house")));
        assert_eq!(request_text(&[0, 0]), Some(Vec::new()));
        assert_eq!(request_text(&[]), None);
        assert_eq!(request_text(&valid[..valid.len() - 1]), None);
        assert_eq!(request_text(&valid[..valid.len() - 2]), None);
        assert_eq!(request_text(&bytes(&w("C:\\a.house\0b\0"))), None);
        assert_eq!(request_text(&vec![0; DRAWING_PATH_UNITS * 2 + 2]), None);

        let mut queue = VecDeque::new();
        assert!(queue_drawing(&mut queue, &[]) && queue.is_empty());
        for path in ["a.house", "C:a.house", "C:\\a.png", "\\a.house"] {
            assert!(!queue_drawing(&mut queue, &w(path)), "{path}");
        }
        assert!(queue_drawing(&mut queue, &w("C:\\a.house")));
        assert!(queue_drawing(&mut queue, &w("c:\\A.HOUSE")));
        assert_eq!(queue.len(), 1);
        for i in 1..PENDING_LIMIT {
            let path = format!("\\\\server\\{i}.plan");
            assert!(queue_drawing(&mut queue, &w(&path)));
        }
        assert!(!queue_drawing(&mut queue, &w("C:\\extra.ifc")));
        assert!(queue_drawing(&mut queue, &w("C:\\a.house")));
        assert_eq!(queue.len(), PENDING_LIMIT);
    }

    #[test]
    fn windows_return_only_to_visible_displays() {
        let monitors = [tagRECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }];
        let left = |x, y, w, h| placement(x, y, w, h, &monitors).map(|r| r.left);
        assert_eq!(left(1800.0, 32.0, 990.0, 580.0), Some(1800));
        assert_eq!(left(1801.0, 32.0, 990.0, 580.0), None);
        assert_eq!(left(10.0, 32.0, 989.0, 580.0), None);
        assert_eq!(left(f64::NAN, 32.0, 990.0, 580.0), None);
        assert!(placement(10.0, 10.0, 990.0, 580.0, &[]).is_none());
    }

    // The folders are shared state, so only this test may change them.
    #[test]
    fn backups_keep_the_old_plan_and_spare_unknown_files() {
        let parent = std::env::temp_dir().join(format!("oa-archives-{}", std::process::id()));
        std::fs::create_dir(&parent).unwrap();
        let local: Vec<u16> = parent.as_os_str().encode_wide().collect();
        set_folders(&local, &[]);
        let plan = Wide::new(&[&local[..], &w("\\Jones.house")].concat());
        let size = || file_info(&plan).unwrap().nFileSizeLow;
        let read = |path: &Wide| std::fs::read(OsString::from_wide(path.units())).unwrap();

        assert!(save(&plan, c"{\"n\":1}"));
        let saved = save_locked(&plan, c"{\"n\":2}", None, size());
        assert_eq!(saved, Some(SAVE_COMPLETE));
        assert_eq!(read(&plan), b"{\"n\":2}");
        let (dir, copy) = archive_location(plan.units(), None).unwrap();
        assert_eq!(read(&copy), b"{\"n\":1}");
        assert!(path_leaf(dir.units()).starts_with(&w("Jones_")));

        let base = archive_folder().unwrap();
        let index = join(base.units(), &w("archives.json")).unwrap();
        let rows = read_index(&index).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].locate().is_some());
        let kept = kept_copies(&DrawingPath::new(plan.units()).unwrap());
        assert_eq!(kept.iter().filter(|copy| !copy.recovery).count(), 1);
        assert!(same_text(kept[0].path.units(), copy.units()));
        let other = DrawingPath::new(&w("C:\\Other\\Jones.house")).unwrap();
        assert!(backups_of(&other).unwrap().is_empty());

        // Someone else replaced the backup, so it no longer belongs to us.
        std::fs::write(OsString::from_wide(copy.units()), "someone's file").unwrap();
        let saved = save_locked(&plan, c"{\"n\":3}", None, size());
        assert_eq!(saved, Some(SAVE_NO_ARCHIVE));
        assert_eq!(read(&plan), b"{\"n\":3}");
        assert_eq!(read(&copy), b"someone's file");

        // A second editor is still writing to the archive.
        let lock_path = join(base.units(), &w(".archives.lock")).unwrap();
        let guard = exclusive(&lock_path).unwrap();
        assert!(save_locked(&plan, c"{}", None, size()).is_none());
        std::mem::drop(guard);
        assert!(attributes(&lock_path).is_err_and(|error| not_found(&error)));

        // Damaged indexes are left alone rather than replaced.
        std::fs::write(OsString::from_wide(index.units()), "{").unwrap();
        assert!(read_index(&index).is_none());
        set_folders(&[], &[]);
        assert!(archive_folder().is_none());
        std::fs::remove_dir_all(&parent).unwrap();
    }
}

#[test]
fn drawing_paths_preserve_code_units_and_cannot_overrun_the_editor() {
    let editor = app();
    let mut input = vec![b'x' as u16; DRAWING_PATH_UNITS - 1];
    input[4] = 0xd801;
    let path = DrawingPath::new(&input).unwrap();
    path.store(&editor);
    input.fill(32);
    assert_eq!(DrawingPath::current(&editor).units(), path.units());
    assert_eq!(path.units()[4], 0xd801);
    assert!(DrawingPath::new(&[65, 0, 66]).is_none());
    input.push(32);
    assert!(DrawingPath::new(&input).is_none());
    input.push(0);
    // SAFETY: the input is terminated, but too long to store.
    assert!(unsafe { DrawingPath::from_native(input.as_ptr()) }.is_none());
    DrawingPath::default().store(&editor);
    assert!(DrawingPath::current(&editor).is_empty());
}

#[test]
fn import_extensions_ignore_case_and_folder_names() {
    let path = |name: &str| DrawingPath::new(&utf16_text(name)).unwrap();
    let house = path(r"C:\Folder.PLAN\example.house");
    assert!(house.allowed_target());
    assert!(!house.has_extension(".plan"));
    let binary_plan = path(r"C:\Folder\MODEL.Plan");
    assert!(binary_plan.has_extension(".plan"));
    assert!(!binary_plan.allowed_target());
    assert!(binary_plan.matches(&path(r"c:\folder\Model.plan")));
    assert!(!path("model.plan. ").allowed_target());
}
