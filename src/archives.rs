use crate::*;
static mut root: [u16; 1024] = unsafe { [0; 1024] };
static mut autos: [u16; 1024] = unsafe { [0; 1024] };
static mut legacy: [[u16; 1024]; 3] = unsafe { [[0; 1024]; 3] };
static mut live: *mut c_void = unsafe { null_mut::<c_void>() };
const ARCHIVE_FILES: i32 = 512;
const ARCHIVE_MB: i32 = 512;
const RECOVERY_FILES: i32 = 30;
const RECOVERY_MB: i32 = 256;
unsafe fn join(out: *mut u16, dir: *mut u16, leaf: *mut u16) -> bool {
    if (*dir) == 0 || (*leaf) == 0 || wcslen(dir) + wcslen(leaf) + 2usize > 1024usize {
        return false;
    }
    return swprintf(out, 1024usize, wide_ptr!("%ls\\%ls"), dir, leaf) > 0;
}

unsafe fn folder(path: *mut u16, create: bool) -> bool {
    if (*path) == 0 {
        return false;
    }
    if create {
        CreateDirectoryW(path, null_mut::<_SECURITY_ATTRIBUTES>());
    }
    let flags: u32 = GetFileAttributesW(path);
    return flags != (-1i32 as u32) && (flags & 16u32) != 0 && (flags & 1024u32) == 0;
}

unsafe fn plain(attr: u32) -> bool {
    return attr != (-1i32 as u32) && (attr & ((16 | 1024) as u32)) == 0;
}

unsafe fn leaf_of(path: *mut u16) -> *mut u16 {
    let mut a: *mut u16 = wcsrchr(path, 92u16);
    let b: *mut u16 = wcsrchr(path, 47u16);
    if !b.is_null() && (a.is_null() || b > a) {
        a = b;
    }
    return if !a.is_null() { a.offset(1isize) } else { path };
}

unsafe fn suffix(s: *mut u16, end: *mut u16) -> bool {
    let n: usize = wcslen(s);
    let m: usize = wcslen(end);
    return n >= m && _wcsicmp(s.offset(n as isize).offset(-(m as isize)), end) == 0;
}

unsafe fn utf(dst: *mut i8, cap: i32, s: *mut u16) -> bool {
    return WideCharToMultiByte(
        65001u32,
        128u32,
        s,
        -1i32,
        dst,
        cap,
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) > 0;
}

unsafe fn timestamp(t: _FILETIME) -> u64 {
    return (((t.dwHighDateTime as u64) << 32) | (t.dwLowDateTime as u64));
}

unsafe fn exclusive(path: *mut u16) -> *mut c_void {
    return CreateFileW(
        path,
        2147483648u32 | 1073741824u32,
        0u32,
        null_mut::<_SECURITY_ATTRIBUTES>(),
        1u32,
        (256 | 67108864) as u32,
        null_mut::<c_void>(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn plan_target(path: *mut u16) -> bool {
    if path.is_null() || (*path) == 0 || wcslen(path) > 32730usize {
        return false;
    }
    let name: *mut u16 = leaf_of(path);
    let mut n: usize = wcslen(name);
    while n != 0
        && ((*name.offset((n - 1usize) as isize) as i32) == (32u16 as i32)
            || (*name.offset((n - 1usize) as isize) as i32) == (46u16 as i32))
    {
        n -= 1;
    }
    return (n > 0usize
        && wcschr(name, 58u16).is_null()
        && (n < 5usize
            || _wcsnicmp(
                name.offset(n as isize).offset(-5isize),
                wide_ptr!(".plan"),
                5usize,
            ) != 0));
}

unsafe fn drawing_path(path: *mut u16) -> bool {
    return !path.is_null()
        && (*path as i32) != 0
        && ((suffix(path, wide_ptr!(".house")) as i32) != 0
            || (suffix(path, wide_ptr!(".plan")) as i32) != 0
            || (suffix(path, wide_ptr!(".json")) as i32) != 0
            || (suffix(path, wide_ptr!(".ifc")) as i32) != 0
            || (suffix(path, wide_ptr!(".dxf")) as i32) != 0
            || (suffix(path, wide_ptr!(".dwg")) as i32) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn dropped_drawing(files: *mut c_void, path: *mut u16) -> bool {
    let n: u32 = if !files.is_null() {
        DragQueryFileW(files, 2147483647u32 * 2u32 + 1u32, null_mut::<u16>(), 0u32)
    } else {
        0u32
    };
    {
        let mut i: u32 = 0u32;
        while i < n {
            {
                let len: u32 = DragQueryFileW(files, i, null_mut::<u16>(), 0u32);
                if (len != 0
                    && len < 32768u32
                    && DragQueryFileW(files, i, path, 32768u32) == len
                    && (drawing_path(path) as i32) != 0)
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    (*path.offset(0isize)) = 0u16;
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn plan_argument(argc: i32, argv: *mut *mut u16, path: *mut u16) -> bool {
    {
        let mut i: i32 = 1;
        'cycle1: while !argv.is_null() && i < argc {
            {
                let arg: *mut u16 = *argv.offset(i as isize);
                if !drawing_path(arg) || (*arg as i32) == (45u16 as i32) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let n: u32 = GetFullPathNameW(arg, 32768u32, path, null_mut::<*mut u16>());
                if n > 0u32 && n < 32768u32 {
                    return true;
                }
            }
            i += 1;
        }
    }
    (*path.offset(0isize)) = 0u16;
    return false;
}

const OPEN_DRAWING: i32 = 1329672241;
static mut pending: [*mut u16; 16] = unsafe { [null_mut::<u16>(); 16] };
static mut queued: i32 = unsafe { 0 };
#[no_mangle]
pub unsafe extern "C" fn next_drawing() -> *mut u16 {
    if queued == 0 {
        return null_mut::<u16>();
    }
    let path: *mut u16 = *(&raw mut pending as *mut *mut u16).offset(0isize);
    memmove(
        (&raw mut pending as *mut *mut u16) as *mut c_void,
        (&raw mut pending as *mut *mut u16).offset(1isize) as *mut c_void,
        (({
            let place = &raw mut queued;
            *place -= 1;
            *place
        } as usize)
            * size_of::<*mut u16>()),
    );
    (*(&raw mut pending as *mut *mut u16).offset(queued as isize)) = null_mut::<u16>();
    return path;
}

unsafe fn editor_window(h: *mut c_void) -> bool {
    let mut pid: u32 = 0u32;
    if h.is_null() || GetWindowThreadProcessId(h, &raw mut pid) == 0 || pid == 0 {
        return false;
    }
    if pid == GetCurrentProcessId() {
        return true;
    }
    let process: *mut c_void = OpenProcess(4096u32, 0, pid);
    if process.is_null() {
        return false;
    }
    let mut len: u32 = 32768u32;
    let mine: *mut u16 = (resize(null_mut::<c_void>(), 32768usize * size_of::<u16>()) as *mut u16);
    let other: *mut u16 = (resize(null_mut::<c_void>(), 32768usize * size_of::<u16>()) as *mut u16);
    let n: u32 = GetModuleFileNameW(null_mut::<c_void>(), mine, 32768u32);
    let ok: bool = (n != 0
        && n < 32768u32
        && QueryFullProcessImageNameW(process, 0u32, other, &raw mut len) != 0
        && CompareStringOrdinal(mine, n as i32, other, len as i32, 1) == 2);
    CloseHandle(process);
    free(mine as *mut c_void);
    free(other as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn request_drawing(
    sender: *mut c_void,
    request: *mut tagCOPYDATASTRUCT,
) -> bool {
    if (request.is_null()
        || (*request).dwData != (OPEN_DRAWING as u64)
        || (*request).lpData.is_null()
        || ((*request).cbData as usize) < size_of::<u16>()
        || ((*request).cbData as usize) > 32768usize * size_of::<u16>()
        || (((*request).cbData as usize) % size_of::<u16>()) != 0
        || !editor_window(sender))
    {
        return false;
    }
    let n: usize = (((*request).cbData as usize) / size_of::<u16>());
    let file: *mut u16 = (*request).lpData as *mut u16;
    if (*file.offset((n - 1usize) as isize) as i32) != 0 || wcslen(file) != n - 1usize {
        return false;
    }
    if (*file) == 0 {
        return true;
    }
    if (!drawing_path(file)
        || n < 4usize
        || !(((*file.offset(1isize) as i32) == (58u16 as i32)
            && (*file.offset(2isize) as i32) == (92u16 as i32))
            || ((*file.offset(0isize) as i32) == (92u16 as i32)
                && (*file.offset(1isize) as i32) == (92u16 as i32))))
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < queued {
            if _wcsicmp(
                file,
                *(&raw mut pending as *mut *mut u16).offset(i as isize),
            ) == 0
            {
                return true;
            }
            i += 1;
        }
    }
    if (queued == ((size_of::<[*mut u16; 16]>() / size_of::<*mut u16>()) as i32)) {
        return false;
    }
    (*(&raw mut pending as *mut *mut u16).offset(queued as isize)) =
        (resize(null_mut::<c_void>(), (*request).cbData as usize) as *mut u16);
    memcpy(
        *(&raw mut pending as *mut *mut u16).offset({
            let place = &raw mut queued;
            let old = *place;
            *place += 1;
            old
        } as isize) as *mut c_void,
        file as *mut c_void,
        (*request).cbData as usize,
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn forward_drawing(peer: *mut c_void, path: *mut u16) -> bool {
    if !editor_window(peer) || path.is_null() || wcslen(path) >= 32768usize {
        return false;
    }
    let sender: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        0u32,
        0,
        0,
        0,
        0,
        -3i32 as *mut c_void,
        null_mut::<c_void>(),
        GetModuleHandleW(null_mut::<u16>()),
        null_mut::<c_void>(),
    );
    if sender.is_null() {
        return false;
    }
    let mut request: tagCOPYDATASTRUCT = tagCOPYDATASTRUCT {
        dwData: OPEN_DRAWING as u64,
        cbData: (((wcslen(path) + 1usize) * size_of::<u16>()) as u32),
        lpData: path as *mut c_void,
    };
    let mut accepted: u64 = 0u64;
    let ok: bool = SendMessageTimeoutW(
        peer,
        74u32,
        sender as u64,
        &raw mut request as i64,
        (2 | 1) as u32,
        10000u32,
        &raw mut accepted,
    ) != 0
        && accepted != 0;
    DestroyWindow(sender);
    if ok {
        PostMessageW(peer, 0u32, 0u64, 0i64);
    }
    return ok;
}

unsafe extern "C" fn find_editor(h: *mut c_void, out: i64) -> i32 {
    let mut name: [u16; 80] = [0; 80];
    if (GetClassNameW(
        h,
        &raw mut name as *mut u16,
        ((size_of::<[u16; 80]>() / size_of::<u16>()) as i32),
    ) != 0
        && wcscmp(&raw mut name as *mut u16, wide_ptr!("OpenArchitect")) == 0
        && (editor_window(h) as i32) != 0)
    {
        (*(out as *mut *mut c_void)) = h;
        return 0;
    }
    return 1;
}

#[no_mangle]
pub unsafe extern "C" fn running_editor() -> *mut c_void {
    let mut peer: *mut c_void = null_mut::<c_void>();
    EnumWindows(find_editor as *mut c_void, &raw mut peer as i64);
    return peer;
}

#[no_mangle]
pub unsafe extern "C" fn window_placement(
    entry: *mut Json,
    monitors: *mut tagRECT,
    n: i32,
    out: *mut tagRECT,
) -> bool {
    let x: f64 = number(entry, c"x".as_ptr().cast_mut(), f32::NAN as f64);
    let y: f64 = number(entry, c"y".as_ptr().cast_mut(), f32::NAN as f64);
    let w: f64 = num(entry, c"width".as_ptr().cast_mut());
    let h: f64 = num(entry, c"height".as_ptr().cast_mut());
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, (x + y + w + h) as f64) <= 0)
        || fabs(x) > 1000000.0f64
        || fabs(y) > 1000000.0f64
        || w < (MIN_DESKTOP_WIDTH as f64)
        || h < (MIN_DESKTOP_HEIGHT as f64)
        || w > 65536.0f64
        || h > 65536.0f64)
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let r: tagRECT = *monitors.offset(i as isize);
                if fmin(x + w, r.right as f64) - fmax(x, r.left as f64) >= 120.0f64
                    && fmin(y + 60.0f64, r.bottom as f64) - fmax(y, r.top as f64) >= 30.0f64
                {
                    (*out) = tagRECT {
                        left: round(x) as i32,
                        top: round(y) as i32,
                        right: round(x + w) as i32,
                        bottom: round(y + h) as i32,
                    };
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

// Preserve the requested size across scale changes, while fitting the window
// on the available work area when the original display is no longer present.

#[no_mangle]
pub unsafe extern "C" fn desktop_bounds(
    saved: tagRECT,
    old_dpi: i32,
    dpi: i32,
    work: tagRECT,
) -> tagRECT {
    let width: i32 = work.right - work.left;
    let height: i32 = work.bottom - work.top;
    let mut w: i32 = MulDiv(saved.right - saved.left, dpi, old_dpi);
    let mut h: i32 = MulDiv(saved.bottom - saved.top, dpi, old_dpi);
    w = fmin(
        width as f64,
        fmax(MulDiv(MIN_DESKTOP_WIDTH, dpi, 96) as f64, w as f64),
    ) as i32;
    h = fmin(
        height as f64,
        fmax(MulDiv(MIN_DESKTOP_HEIGHT, dpi, 96) as f64, h as f64),
    ) as i32;
    let x: i32 = clamp(saved.left as f64, work.left as f64, (work.right - w) as f64) as i32;
    let y: i32 = clamp(saved.top as f64, work.top as f64, (work.bottom - h) as f64) as i32;
    return tagRECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
}

#[no_mangle]
pub unsafe extern "C" fn recovery_init(local: *mut u16, roaming: *mut u16) {
    recovery_close(false);
    (*(&raw mut root as *mut u16)) = {
        let value = 0u16;
        (*(&raw mut autos as *mut u16)) = value;
        value
    };
    memset(
        (&raw mut legacy as *mut [u16; 1024]) as *mut c_void,
        0,
        size_of::<[[u16; 1024]; 3]>(),
    );
    if (!local.is_null() && (*local as i32) != 0 && wcslen(local) < 630usize) {
        swprintf(
            &raw mut root as *mut u16,
            (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\\OpenArchitect-Archives"),
            local,
        );
        join(
            &raw mut autos as *mut u16,
            &raw mut root as *mut u16,
            wide_ptr!("AutoSave"),
        );
        join(
            (&raw mut legacy as *mut [u16; 1024]).offset(0isize) as *mut u16,
            local,
            wide_ptr!("OpenArchitect-recovery.house"),
        );
    }
    if (!roaming.is_null() && (*roaming as i32) != 0 && wcslen(roaming) < 630usize) {
        join(
            (&raw mut legacy as *mut [u16; 1024]).offset(1isize) as *mut u16,
            roaming,
            wide_ptr!("Open Architect\\Archives\\AutoSave"),
        );
        join(
            (&raw mut legacy as *mut [u16; 1024]).offset(2isize) as *mut u16,
            roaming,
            wide_ptr!("Open 3D House Designer\\Archives\\AutoSave"),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn archive_root() -> *mut u16 {
    return &raw mut root as *mut u16;
}

// Match the earlier desktop app's path suffix, used to distinguish plans
// with the same file name in different folders.

unsafe fn path_tag(path: *mut u16, tag: *mut u16) -> bool {
    let full: *mut u16 = (resize(null_mut::<c_void>(), 32768usize * size_of::<u16>()) as *mut u16);
    let n: u32 = GetFullPathNameW(path, 32768u32, full, null_mut::<*mut u16>());
    let mut ok: bool = false;
    if n != 0 && n < 32768u32 {
        CharLowerBuffW(full, n);
        let key: *mut i8 =
            (resize(null_mut::<c_void>(), 4usize * (n as usize) + 1usize) as *mut i8);
        let mut provider: u64 = 0u64;
        let mut hash: u64 = 0u64;
        let mut digest: [u8; 20] = [0; 20];
        let mut len: u32 = (size_of::<[u8; 20]>() as u32);
        if ((utf(key, (n as i32) * 4 + 1, full) as i32) != 0
            && CryptAcquireContextW(
                &raw mut provider,
                null_mut::<u16>(),
                null_mut::<u16>(),
                24u32,
                4026531840u32,
            ) != 0
            && CryptCreateHash(
                provider,
                ((((4 << 13) | 0) | 4) as u32),
                0u64,
                0u32,
                &raw mut hash,
            ) != 0
            && CryptHashData(hash, key as *mut u8, strlen(key) as u32, 0u32) != 0
            && CryptGetHashParam(hash, 2u32, &raw mut digest as *mut u8, &raw mut len, 0u32) != 0)
        {
            swprintf(
                tag,
                9usize,
                wide_ptr!("%02x%02x%02x%02x"),
                *(&raw mut digest as *mut u8).offset(0isize) as i32,
                *(&raw mut digest as *mut u8).offset(1isize) as i32,
                *(&raw mut digest as *mut u8).offset(2isize) as i32,
                *(&raw mut digest as *mut u8).offset(3isize) as i32,
            );
            ok = true;
        }
        if hash != 0 {
            CryptDestroyHash(hash);
        }
        if provider != 0 {
            CryptReleaseContext(provider, 0u32);
        }
        free(key as *mut c_void);
    }
    free(full as *mut c_void);
    return ok;
}

unsafe fn safe_name(out: *mut u16, name: *mut u16, n: usize) {
    let mut j: i32 = 0;
    let mut bad: bool = false;
    {
        let mut i: usize = 0usize;
        while i < n && j < 60 {
            {
                let c: u16 = *name.offset(i as isize);
                if (((c as i32) >= (97u16 as i32) && (c as i32) <= (122u16 as i32))
                    || ((c as i32) >= (65u16 as i32) && (c as i32) <= (90u16 as i32))
                    || ((c as i32) >= (48u16 as i32) && (c as i32) <= (57u16 as i32))
                    || !wcschr(wide_ptr!("_ .()-"), c).is_null())
                {
                    (*out.offset({
                        let place = &raw mut j;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = c;
                    bad = false;
                } else if !bad {
                    bad = true;
                    (*out.offset({
                        let place = &raw mut j;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = 95u16;
                }
            }
            i += 1;
        }
    }
    (*out.offset(j as isize)) = 0u16;
    if j == 0 {
        wcscpy(out, wide_ptr!("Plan"));
    }
}

#[no_mangle]
pub unsafe extern "C" fn archive_paths(
    path: *mut u16,
    mut stamp: *mut _SYSTEMTIME,
    dir: *mut u16,
    file: *mut u16,
) -> bool {
    if (*(&raw mut root as *mut u16)) == 0 || !plan_target(path) {
        return false;
    }
    let name: *mut u16 = leaf_of(path);
    let mut ext: *mut u16 = wcsrchr(name, 46u16);
    let len: usize = if !ext.is_null() && ext != name {
        (ext.offset_from(name) as usize)
    } else {
        wcslen(name)
    };
    if ext.is_null() || ext == name {
        ext = wide_ptr!(".house");
    }
    if wcslen(name) > 255usize {
        return false;
    }
    let mut safe: [u16; 61] = [0; 61];
    let mut tag: [u16; 9] = [0; 9];
    let mut folder_name: [u16; 80] = [0; 80];
    safe_name(&raw mut safe as *mut u16, name, len);
    if !path_tag(path, &raw mut tag as *mut u16) {
        return false;
    }
    swprintf(
        &raw mut folder_name as *mut u16,
        (((size_of::<[u16; 80]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%ls_%ls"),
        &raw mut safe as *mut u16,
        &raw mut tag as *mut u16,
    );
    if !join(
        dir,
        &raw mut root as *mut u16,
        &raw mut folder_name as *mut u16,
    ) {
        return false;
    }
    let mut tail: [u16; 40] = [
        0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut leaf: [u16; 320] = [0; 320];
    let mut now: _SYSTEMTIME = zeroed::<_SYSTEMTIME>();
    if stamp.is_null() {
        GetLocalTime(&raw mut now);
        stamp = &raw mut now;
    }
    if is(
        app.prefs,
        c"autoArchive".as_ptr().cast_mut(),
        c"hourly".as_ptr().cast_mut(),
    ) {
        swprintf(
            &raw mut tail as *mut u16,
            (((size_of::<[u16; 40]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("_%u_%u_%u_%u"),
            (*stamp).wYear as i32,
            (*stamp).wMonth as i32,
            (*stamp).wDay as i32,
            (*stamp).wHour as i32,
        );
    } else if is(
        app.prefs,
        c"autoArchive".as_ptr().cast_mut(),
        c"daily".as_ptr().cast_mut(),
    ) {
        swprintf(
            &raw mut tail as *mut u16,
            (((size_of::<[u16; 40]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("_%u_%u_%u"),
            (*stamp).wYear as i32,
            (*stamp).wMonth as i32,
            (*stamp).wDay as i32,
        );
    }
    let wrote: i32 = swprintf(
        &raw mut leaf as *mut u16,
        (((size_of::<[u16; 320]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%.*ls%ls%ls"),
        len as i32,
        name,
        &raw mut tail as *mut u16,
        ext,
    );
    return (wrote > 0 && wrote <= 255 && (join(file, dir, &raw mut leaf as *mut u16) as i32) != 0);
}

// Only files in the program's own index whose size and last-write time
// still match are eligible for automatic deletion.

unsafe fn indexed_path(row: *mut Json, dir: *mut u16, file: *mut u16) -> bool {
    let mut group: [u16; 80] = [0; 80];
    let mut leaf: [u16; 256] = [0; 256];
    wide(
        &raw mut group as *mut u16,
        ((size_of::<[u16; 80]>() / size_of::<u16>()) as i32),
        text(row, c"group".as_ptr().cast_mut()),
    );
    wide(
        &raw mut leaf as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(row, c"name".as_ptr().cast_mut()),
    );
    let n: usize = wcslen(&raw mut group as *mut u16);
    if (n < 10usize
        || (*(&raw mut group as *mut u16).offset((n - 9usize) as isize) as i32) != (95u16 as i32)
        || wcsspn(
            (&raw mut group as *mut u16)
                .offset(n as isize)
                .offset(-8isize),
            wide_ptr!("0123456789abcdef"),
        ) != 8usize
        || !wcspbrk(&raw mut group as *mut u16, wide_ptr!("\\/:")).is_null()
        || !wcspbrk(&raw mut leaf as *mut u16, wide_ptr!("\\/:")).is_null()
        || wcscmp(&raw mut leaf as *mut u16, wide_ptr!("..")) == 0
        || wcscmp(&raw mut leaf as *mut u16, wide_ptr!(".")) == 0
        || !join(dir, &raw mut root as *mut u16, &raw mut group as *mut u16)
        || !folder(dir, false)
        || !join(file, dir, &raw mut leaf as *mut u16))
    {
        return false;
    }
    let mut info: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
    return GetFileAttributesExW(file, GetFileExInfoStandard, &raw mut info as *mut c_void) != 0
        && (plain(info.dwFileAttributes) as i32) != 0
        && info.nFileSizeHigh == 0
        && (info.nFileSizeLow as f64) == num(row, c"bytes".as_ptr().cast_mut())
        && timestamp(info.ftLastWriteTime) / 10000u64
            == (clamp(num(row, c"time".as_ptr().cast_mut()), 0.0f64, 1e+16f64) as u64);
}

unsafe fn write_index(path: *mut u16, index: *mut Json) -> bool {
    let raw: *mut i8 = encode(index);
    let ok: bool = (!raw.is_null()
        && strlen(raw) <= ((1024u32 * 1024u32) as usize)
        && (save_bytes(path, raw) as i32) != 0);
    free(raw as *mut c_void);
    return ok;
}

unsafe fn read_index(path: *mut u16) -> *mut Json {
    let mut info: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
    if GetFileAttributesExW(path, GetFileExInfoStandard, &raw mut info as *mut c_void) == 0 {
        return if GetLastError() == 2u32 {
            node(ARRAY)
        } else {
            null_mut::<Json>()
        };
    }
    if !plain(info.dwFileAttributes)
        || info.nFileSizeHigh != 0
        || info.nFileSizeLow > 1024u32 * 1024u32
    {
        return null_mut::<Json>();
    }
    let index: *mut Json = read_plan(path);
    if index.is_null() || (*index).kind != ARRAY || count(index) > ARCHIVE_FILES + 1 {
        drop(index);
        return null_mut::<Json>();
    }
    return index;
}

unsafe fn prune_archives(index: *mut Json, latest: *mut Json, full: *mut bool) -> bool {
    let mut bytes: u64 = 0u64;
    let mut dated: i32 = 0;
    let limit: i32 = clamp(
        number(app.prefs, c"autoArchiveMax".as_ptr().cast_mut(), 30.0f64),
        1.0f64,
        999.0f64,
    ) as i32;
    let mut dir: [u16; 1024] = [0; 1024];
    let mut file: [u16; 1024] = [0; 1024];
    {
        let mut i: i32 = count(index) - 1;
        'cycle1: while i >= 0 {
            {
                let row: *mut Json = at(index, i);
                if row != latest
                    && (!indexed_path(row, &raw mut dir as *mut u16, &raw mut file as *mut u16)
                        || ((is(
                            row,
                            c"group".as_ptr().cast_mut(),
                            text(latest, c"group".as_ptr().cast_mut()),
                        ) as i32)
                            != 0
                            && (is(
                                row,
                                c"name".as_ptr().cast_mut(),
                                text(latest, c"name".as_ptr().cast_mut()),
                            ) as i32)
                                != 0))
                {
                    remove_at(index, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                bytes += num(row, c"bytes".as_ptr().cast_mut()) as u64;
                if (flag(row, c"dated".as_ptr().cast_mut()) as i32) != 0
                    && (is(
                        row,
                        c"group".as_ptr().cast_mut(),
                        text(latest, c"group".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                {
                    dated += 1;
                }
            }
            i -= 1;
        }
    }
    (*full) = dated >= limit && (flag(latest, c"dated".as_ptr().cast_mut()) as i32) != 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(index) - 1 {
            let row: *mut Json = at(index, i);
            let same: bool = (flag(row, c"dated".as_ptr().cast_mut()) as i32) != 0
                && (is(
                    row,
                    c"group".as_ptr().cast_mut(),
                    text(latest, c"group".as_ptr().cast_mut()),
                ) as i32)
                    != 0;
            if ((same as i32) != 0 && dated > limit)
                || count(index) > ARCHIVE_FILES
                || bytes > (ARCHIVE_MB as u64) * (1024u64 * 1024u64)
            {
                if (indexed_path(row, &raw mut dir as *mut u16, &raw mut file as *mut u16) as i32)
                    != 0
                    && DeleteFileW(&raw mut file as *mut u16) != 0
                {
                    bytes -= num(row, c"bytes".as_ptr().cast_mut()) as u64;
                    if same {
                        dated -= 1;
                    }
                    remove_at(index, i);
                    RemoveDirectoryW(&raw mut dir as *mut u16);
                    {
                        continue 'cycle2;
                    }
                }
            }
            i += 1;
        }
    }
    return (count(index) <= ARCHIVE_FILES
        && bytes <= (ARCHIVE_MB as u64) * (1024u64 * 1024u64)
        && dated <= limit);
}

unsafe fn backup(path: *mut u16, data: *mut i8, stamp: *mut _SYSTEMTIME, size: u32) -> i32 {
    let mut dir: [u16; 1024] = [0; 1024];
    let mut file: [u16; 1024] = [0; 1024];
    let mut index_path: [u16; 1024] = [0; 1024];
    let mut staging: [u16; 1024] = [0; 1024];
    if !archive_paths(
        path,
        stamp,
        &raw mut dir as *mut u16,
        &raw mut file as *mut u16,
    ) || !folder(&raw mut dir as *mut u16, true)
        || !join(
            &raw mut index_path as *mut u16,
            &raw mut root as *mut u16,
            wide_ptr!("archives.json"),
        )
        || !join(
            &raw mut staging as *mut u16,
            &raw mut root as *mut u16,
            wide_ptr!(".open-architect-archive.tmp"),
        )
        || _wcsicmp(&raw mut file as *mut u16, path) == 0
    {
        return if (save_bytes(path, data) as i32) != 0 {
            SAVE_NO_ARCHIVE
        } else {
            SAVE_ERROR
        };
    }
    let index: *mut Json = read_index(&raw mut index_path as *mut u16);
    let dated: bool = (is(
        app.prefs,
        c"autoArchive".as_ptr().cast_mut(),
        c"daily".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            app.prefs,
            c"autoArchive".as_ptr().cast_mut(),
            c"hourly".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    if plain(GetFileAttributesW(&raw mut staging as *mut u16)) {
        DeleteFileW(&raw mut staging as *mut u16);
    }
    let mut name: [i8; 1024] = [0; 1024];
    let mut group: [i8; 320] = [0; 320];
    let mut mine: bool = GetFileAttributesW(&raw mut file as *mut u16) == (-1i32 as u32);
    let mut known_dir: [u16; 1024] = [0; 1024];
    let mut known_file: [u16; 1024] = [0; 1024];
    {
        let mut j: i32 = count(index) - 1;
        while j >= 0 {
            {
                if !indexed_path(
                    at(index, j),
                    &raw mut known_dir as *mut u16,
                    &raw mut known_file as *mut u16,
                ) {
                    remove_at(index, j);
                } else if _wcsicmp(&raw mut known_file as *mut u16, &raw mut file as *mut u16) == 0
                {
                    mine = true;
                }
            }
            j -= 1;
        }
    }
    if (index.is_null()
        || !mine
        || !utf(
            &raw mut name as *mut i8,
            (size_of::<[i8; 1024]>() as i32),
            leaf_of(&raw mut file as *mut u16),
        )
        || !utf(
            &raw mut group as *mut i8,
            (size_of::<[i8; 320]>() as i32),
            leaf_of(&raw mut dir as *mut u16),
        )
        || CopyFileW(path, &raw mut staging as *mut u16, 1) == 0)
    {
        drop(index);
        RemoveDirectoryW(&raw mut dir as *mut u16);
        return if (save_bytes(path, data) as i32) != 0 {
            SAVE_NO_ARCHIVE
        } else {
            SAVE_ERROR
        };
    }
    let mut result: i32 = SAVE_ERROR;
    if save_bytes(path, data) {
        result = SAVE_NO_ARCHIVE;
        let mut info: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
        if GetFileAttributesExW(
            &raw mut staging as *mut u16,
            GetFileExInfoStandard,
            &raw mut info as *mut c_void,
        ) != 0
            && info.nFileSizeHigh == 0u32
            && info.nFileSizeLow == size
        {
            let mut full: bool = false;
            if count(index) > ARCHIVE_FILES {
                prune_archives(index, at(index, count(index) - 1), &raw mut full);
            }
            let row: *mut Json = push(index, node(OBJECT));
            setstr(row, c"group".as_ptr().cast_mut(), &raw mut group as *mut i8);
            setstr(row, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
            setnum(row, c"bytes".as_ptr().cast_mut(), size as f64);
            setnum(
                row,
                c"time".as_ptr().cast_mut(),
                (timestamp(info.ftLastWriteTime) / 10000u64) as f64,
            );
            setbool(row, c"dated".as_ptr().cast_mut(), dated);
            if (count(index) <= ARCHIVE_FILES + 1
                && (write_index(&raw mut index_path as *mut u16, index) as i32) != 0
                && MoveFileExW(
                    &raw mut staging as *mut u16,
                    &raw mut file as *mut u16,
                    (1 | 8) as u32,
                ) != 0)
            {
                let ok: bool = prune_archives(index, row, &raw mut full);
                if (write_index(&raw mut index_path as *mut u16, index) as i32) != 0
                    && (ok as i32) != 0
                {
                    result = if (full as i32) != 0 {
                        SAVE_ARCHIVE_FULL
                    } else {
                        SAVE_COMPLETE
                    };
                }
            } else {
                remove_at(index, count(index) - 1);
                write_index(&raw mut index_path as *mut u16, index);
            }
        }
    }
    DeleteFileW(&raw mut staging as *mut u16);
    RemoveDirectoryW(&raw mut dir as *mut u16);
    drop(index);
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn save_with_archive(
    path: *mut u16,
    data: *mut i8,
    stamp: *mut _SYSTEMTIME,
) -> i32 {
    if !plan_target(path) || data.is_null() || strlen(data) > ((32u32 * 1024u32 * 1024u32) as usize)
    {
        return SAVE_ERROR;
    }
    let mut info: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
    if (is(
        app.prefs,
        c"autoArchive".as_ptr().cast_mut(),
        c"off".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || GetFileAttributesExW(path, GetFileExInfoStandard, &raw mut info as *mut c_void) == 0
    {
        return if (save_bytes(path, data) as i32) != 0 {
            SAVE_COMPLETE
        } else {
            SAVE_ERROR
        };
    }
    let mut lock: [u16; 1024] = [0; 1024];
    if !plain(info.dwFileAttributes)
        || info.nFileSizeHigh != 0
        || info.nFileSizeLow > 32u32 * 1024u32 * 1024u32
        || !folder(&raw mut root as *mut u16, true)
        || !join(
            &raw mut lock as *mut u16,
            &raw mut root as *mut u16,
            wide_ptr!(".archives.lock"),
        )
    {
        return if (save_bytes(path, data) as i32) != 0 {
            SAVE_NO_ARCHIVE
        } else {
            SAVE_ERROR
        };
    }
    let guard: *mut c_void = exclusive(&raw mut lock as *mut u16);
    if guard == ((-1i32 as i64) as *mut c_void) {
        return if (save_bytes(path, data) as i32) != 0 {
            SAVE_NO_ARCHIVE
        } else {
            SAVE_ERROR
        };
    }
    let result: i32 = backup(path, data, stamp, info.nFileSizeLow);
    CloseHandle(guard);
    return result;
}

unsafe extern "C" fn recent_first(left: *mut c_void, right: *mut c_void) -> i32 {
    let a: *mut Json = *(left as *mut *mut Json);
    let b: *mut Json = *(right as *mut *mut Json);
    let diff: f64 = num(b, c"time".as_ptr().cast_mut()) - num(a, c"time".as_ptr().cast_mut());
    return if diff > 0.0f64 {
        1
    } else {
        (if diff < 0.0f64 {
            (-1i32)
        } else {
            strcmp(
                text(a, c"file".as_ptr().cast_mut()),
                text(b, c"file".as_ptr().cast_mut()),
            )
        })
    };
}

unsafe fn claim(path: *mut u16) -> *mut c_void {
    let mut lock: [u16; 1030] = [0; 1030];
    if wcslen(path) > 1023usize {
        return (-1i32 as i64) as *mut c_void;
    }
    swprintf(
        &raw mut lock as *mut u16,
        (((size_of::<[u16; 1030]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%ls.live"),
        path,
    );
    return exclusive(&raw mut lock as *mut u16);
}

unsafe fn live_copy(path: *mut u16) -> bool {
    if (*(&raw mut app.recovery as *mut u16) as i32) != 0
        && _wcsicmp(path, &raw mut app.recovery as *mut u16) == 0
    {
        return true;
    }
    let mut lock: [u16; 1030] = [0; 1030];
    swprintf(
        &raw mut lock as *mut u16,
        (((size_of::<[u16; 1030]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%ls.live"),
        path,
    );
    let file: u32 = GetFileAttributesW(&raw mut lock as *mut u16);
    return file != (-1i32 as u32) || GetLastError() != 2u32;
}

unsafe fn recovery_name(name: *mut u16) -> bool {
    return wcsncmp(name, wide_ptr!("doc-"), 4usize) == 0
        && wcsspn(name.offset(4isize), wide_ptr!("0123456789abcdefABCDEF")) == 32usize
        && (*name.offset(36isize) as i32) == (95u16 as i32)
        && wcslen(name) > 37usize + wcslen(wide_ptr!("_auto_save.house"))
        && (suffix(name, wide_ptr!("_auto_save.house")) as i32) != 0;
}

unsafe fn entry_info(
    rows: *mut Json,
    path: *mut u16,
    owned: bool,
    busy: bool,
    info: *mut _WIN32_FILE_ATTRIBUTE_DATA,
) {
    if !plain((*info).dwFileAttributes)
        || (*info).nFileSizeHigh != 0
        || (*info).nFileSizeLow == 0
        || (*info).nFileSizeLow > 32u32 * 1024u32 * 1024u32
        || count(rows) >= 4096
    {
        return;
    }
    let mut local: _FILETIME = zeroed::<_FILETIME>();
    let mut date: _SYSTEMTIME = zeroed::<_SYSTEMTIME>();
    if FileTimeToLocalFileTime(&raw mut (*info).ftLastWriteTime, &raw mut local) == 0
        || FileTimeToSystemTime(&raw mut local, &raw mut date) == 0
    {
        return;
    }
    let mut name: [u16; 256] = [0; 256];
    let leaf: *mut u16 = leaf_of(path);
    if (wcslen(leaf) >= (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize)) {
        return;
    }
    wcscpy(
        &raw mut name as *mut u16,
        if (owned as i32) != 0 {
            leaf.offset(37isize)
        } else {
            leaf
        },
    );
    if suffix(&raw mut name as *mut u16, wide_ptr!("_auto_save.house")) {
        (*(&raw mut name as *mut u16).offset(
            (wcslen(&raw mut name as *mut u16) - wcslen(wide_ptr!("_auto_save.house"))) as isize,
        )) = 0u16;
    }
    let mut file: [i8; 4096] = [0; 4096];
    let mut title: [i8; 1024] = [0; 1024];
    let mut label: [i8; 1200] = [0; 1200];
    let mut hint: [i8; 4500] = [0; 4500];
    if (!utf(
        &raw mut file as *mut i8,
        (size_of::<[i8; 4096]>() as i32),
        path,
    ) || !utf(
        &raw mut title as *mut i8,
        (size_of::<[i8; 1024]>() as i32),
        &raw mut name as *mut u16,
    )) {
        return;
    }
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 1200]>(),
        c"%04u-%02u-%02u  %02u:%02u    %s".as_ptr().cast_mut(),
        date.wYear as i32,
        date.wMonth as i32,
        date.wDay as i32,
        date.wHour as i32,
        date.wMinute as i32,
        &raw mut title as *mut i8,
    );
    snprintf(
        &raw mut hint as *mut i8,
        size_of::<[i8; 4500]>(),
        c"%s    (%.1f KB)".as_ptr().cast_mut(),
        &raw mut file as *mut i8,
        ((*info).nFileSizeLow as f64) / 1024.0f64,
    );
    let o: *mut Json = list_row(rows, &raw mut label as *mut i8, &raw mut hint as *mut i8);
    setstr(o, c"file".as_ptr().cast_mut(), &raw mut file as *mut i8);
    setnum(o, c"bytes".as_ptr().cast_mut(), (*info).nFileSizeLow as f64);
    setnum(
        o,
        c"time".as_ptr().cast_mut(),
        (timestamp((*info).ftLastWriteTime) / 10000u64) as f64,
    );
    setbool(o, c"owned".as_ptr().cast_mut(), owned);
    setbool(o, c"live".as_ptr().cast_mut(), busy);
}

unsafe fn scan_recoveries(rows: *mut Json, dir: *mut u16, owned: bool, include_live: bool) {
    let mut mask: [u16; 1024] = [0; 1024];
    let mut file: [u16; 1024] = [0; 1024];
    if !folder(dir, false)
        || !join(
            &raw mut mask as *mut u16,
            dir,
            wide_ptr!("*_auto_save.house"),
        )
    {
        return;
    }
    let mut d: _WIN32_FIND_DATAW = zeroed::<_WIN32_FIND_DATAW>();
    let f: *mut c_void = FindFirstFileW(&raw mut mask as *mut u16, &raw mut d);
    if f == ((-1i32 as i64) as *mut c_void) {
        return;
    }
    'cycle1: loop {
        {
            if !plain(d.dwFileAttributes)
                || !join(
                    &raw mut file as *mut u16,
                    dir,
                    &raw mut d.cFileName as *mut u16,
                )
            {
                {
                    if FindNextFileW(f, &raw mut d) == 0 {
                        break;
                    }
                    continue 'cycle1;
                }
            }
            let managed: bool = (owned as i32) != 0
                && (recovery_name(&raw mut d.cFileName as *mut u16) as i32) != 0;
            if (owned as i32) != 0 && !managed {
                {
                    if FindNextFileW(f, &raw mut d) == 0 {
                        break;
                    }
                    continue 'cycle1;
                }
            }
            let busy: bool =
                (managed as i32) != 0 && (live_copy(&raw mut file as *mut u16) as i32) != 0;
            if (busy as i32) != 0 && !include_live {
                {
                    if FindNextFileW(f, &raw mut d) == 0 {
                        break;
                    }
                    continue 'cycle1;
                }
            }
            let mut info: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
            if GetFileAttributesExW(
                &raw mut file as *mut u16,
                GetFileExInfoStandard,
                &raw mut info as *mut c_void,
            ) != 0
            {
                entry_info(
                    rows,
                    &raw mut file as *mut u16,
                    managed,
                    busy,
                    &raw mut info,
                );
            }
        }
        if FindNextFileW(f, &raw mut d) == 0 {
            break;
        }
    }
    FindClose(f);
}

#[no_mangle]
pub unsafe extern "C" fn recovery_list() -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    scan_recoveries(rows, &raw mut autos as *mut u16, true, false);
    let mut info: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
    if (*((&raw mut legacy as *mut [u16; 1024]).offset(0isize) as *mut u16) as i32) != 0
        && GetFileAttributesExW(
            (&raw mut legacy as *mut [u16; 1024]).offset(0isize) as *mut u16,
            GetFileExInfoStandard,
            &raw mut info as *mut c_void,
        ) != 0
    {
        entry_info(
            rows,
            (&raw mut legacy as *mut [u16; 1024]).offset(0isize) as *mut u16,
            false,
            false,
            &raw mut info,
        );
    }
    {
        let mut i: i32 = 1;
        while (i < ((size_of::<[[u16; 1024]; 3]>() / size_of::<[u16; 1024]>()) as i32)) {
            scan_recoveries(
                rows,
                (&raw mut legacy as *mut [u16; 1024]).offset(i as isize) as *mut u16,
                false,
                false,
            );
            i += 1;
        }
    }
    if count(rows) > 1 {
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            recent_first as *mut c_void,
        );
    }
    return rows;
}

unsafe fn trim_recoveries() -> bool {
    let rows: *mut Json = node(ARRAY);
    scan_recoveries(rows, &raw mut autos as *mut u16, true, true);
    if count(rows) > 1 {
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            recent_first as *mut c_void,
        );
    }
    let mut n: i32 = count(rows);
    let mut bytes: u64 = 0u64;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            bytes += num(at(rows, i), c"bytes".as_ptr().cast_mut()) as u64;
            i += 1;
        }
    }
    {
        let mut i: i32 = count(rows) - 1;
        'cycle2: while i >= 0
            && (n > RECOVERY_FILES || bytes > (RECOVERY_MB as u64) * (1024u64 * 1024u64))
        {
            {
                let row: *mut Json = at(rows, i);
                if (flag(row, c"live".as_ptr().cast_mut()) as i32) != 0
                    || !flag(row, c"owned".as_ptr().cast_mut())
                {
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                let mut file: [u16; 1024] = [0; 1024];
                wide(
                    &raw mut file as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    text(row, c"file".as_ptr().cast_mut()),
                );
                if (*(&raw mut file as *mut u16)) == 0 {
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                let guard: *mut c_void = claim(&raw mut file as *mut u16);
                if guard == ((-1i32 as i64) as *mut c_void) {
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                if DeleteFileW(&raw mut file as *mut u16) != 0 {
                    n -= 1;
                    bytes -= num(row, c"bytes".as_ptr().cast_mut()) as u64;
                }
                CloseHandle(guard);
            }
            i -= 1;
        }
    }
    drop(rows);
    return (n <= RECOVERY_FILES && bytes <= (RECOVERY_MB as u64) * (1024u64 * 1024u64));
}

#[no_mangle]
pub unsafe extern "C" fn recovery_close(discard: bool) {
    if !live.is_null() {
        if (discard as i32) != 0 && (*(&raw mut app.recovery as *mut u16) as i32) != 0 {
            DeleteFileW(&raw mut app.recovery as *mut u16);
        }
        CloseHandle(live);
        live = null_mut::<c_void>();
    }
    (*(&raw mut app.recovery as *mut u16).offset(0isize)) = 0u16;
    app.recovery_revision = 18446744073709551615u64;
    app.recovery_time = GetTickCount64();
}

unsafe fn new_recovery() -> bool {
    let mut guid: _GUID = zeroed::<_GUID>();
    let mut key: [u16; 40] = [0; 40];
    let mut name: [u16; 61] = [0; 61];
    let mut file: [u16; 160] = [0; 160];
    if (CoCreateGuid(&raw mut guid) < 0
        || StringFromGUID2(
            &raw mut guid,
            &raw mut key as *mut u16,
            ((size_of::<[u16; 40]>() / size_of::<u16>()) as i32),
        ) == 0)
    {
        return false;
    }
    let mut j: i32 = 0;
    {
        let mut i: i32 = 0;
        while (*(&raw mut key as *mut u16).offset(i as isize)) != 0 {
            if iswctype(*(&raw mut key as *mut u16).offset(i as isize), 128u16) != 0 {
                (*(&raw mut key as *mut u16).offset({
                    let place = &raw mut j;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *(&raw mut key as *mut u16).offset(i as isize);
            }
            i += 1;
        }
    }
    if j != 32 {
        return false;
    }
    (*(&raw mut key as *mut u16).offset(j as isize)) = 0u16;
    let base: *mut u16 = if (*(&raw mut app.path as *mut u16) as i32) != 0 {
        leaf_of(&raw mut app.path as *mut u16)
    } else {
        wide_ptr!("Untitled")
    };
    safe_name(&raw mut name as *mut u16, base, wcslen(base));
    swprintf(
        &raw mut file as *mut u16,
        (((size_of::<[u16; 160]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("doc-%ls_%ls_auto_save.house"),
        &raw mut key as *mut u16,
        &raw mut name as *mut u16,
    );
    if !join(
        &raw mut app.recovery as *mut u16,
        &raw mut autos as *mut u16,
        &raw mut file as *mut u16,
    ) {
        return false;
    }
    let guard: *mut c_void = claim(&raw mut app.recovery as *mut u16);
    if guard == ((-1i32 as i64) as *mut c_void) {
        (*(&raw mut app.recovery as *mut u16).offset(0isize)) = 0u16;
        return false;
    }
    live = guard;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn recovery_due(now: u64, blur: bool) -> bool {
    if !option(app.prefs, c"autosave".as_ptr().cast_mut(), true)
        || !dirty(&raw mut app.doc)
        || (app.spec_edit as i32) != 0
        || (visiting_specs() as i32) != 0
        || app.drag != 0
        || plan().is_null()
        || (*(&raw mut app.doc.history as *mut Snapshot).offset(app.doc.current as isize)).revision
            == app.recovery_revision
    {
        return false;
    }
    let interval: i32 = clamp(
        number(app.prefs, c"recoveryMinutes".as_ptr().cast_mut(), 10.0f64),
        1.0f64,
        120.0f64,
    ) as i32;
    return now >= app.recovery_time
        && now - app.recovery_time
            >= (if (blur as i32) != 0 {
                15000u64
            } else {
                ((interval as u64) * 60000u64)
            });
}

#[no_mangle]
pub unsafe extern "C" fn recovery_update(now: u64, blur: bool) -> bool {
    if !recovery_due(now, blur) {
        return true;
    }
    if !folder(&raw mut root as *mut u16, true)
        || !folder(&raw mut autos as *mut u16, true)
        || (live.is_null() && !new_recovery())
    {
        return false;
    }
    let s: *mut Snapshot =
        (&raw mut app.doc.history as *mut Snapshot).offset(app.doc.current as isize);
    if (*s).json.is_null() || !save_bytes(&raw mut app.recovery as *mut u16, (*s).json) {
        return false;
    }
    app.recovery_time = now;
    app.recovery_revision = (*s).revision;
    return trim_recoveries();
}

#[no_mangle]
pub unsafe extern "C" fn recovery_dialog(mut startup: bool) -> bool {
    let mut restored: bool = false;
    'cycle1: loop {
        let rows: *mut Json = recovery_list();
        if count(rows) == 0 {
            drop(rows);
            if !startup {
                notice(wide_ptr!(
                    "There are no recovery copies from closed sessions."
                ));
            }
            break 'cycle1;
        }
        let n: i32 = choose_item(
            null_mut::<c_void>(),
            wide_ptr!("Recover Auto Save"),
            rows,
            0,
            wide_ptr!("Review"),
        );
        if n < 0 {
            drop(rows);
            break 'cycle1;
        }
        let row: *mut Json = at(rows, n);
        let mut file: [u16; 1024] = [0; 1024];
        wide(
            &raw mut file as *mut u16,
            ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
            text(row, c"file".as_ptr().cast_mut()),
        );
        let owned: bool = flag(row, c"owned".as_ptr().cast_mut());
        drop(rows);
        let mut guard: *mut c_void = (if (owned as i32) != 0 {
            claim(&raw mut file as *mut u16)
        } else {
            null_mut::<c_void>()
        });
        if guard == ((-1i32 as i64) as *mut c_void)
            || !plain(GetFileAttributesW(&raw mut file as *mut u16))
        {
            if !guard.is_null() && guard != ((-1i32 as i64) as *mut c_void) {
                CloseHandle(guard);
            }
            notice(wide_ptr!(
                "This recovery copy is in use or no longer available."
            ));
            break 'cycle1;
        }
        let answer: i32 = if (owned as i32) != 0 {
            native_prompt( app .main, wide_ptr!("Open this copy as an unsaved plan?\n\nYes opens it. No discards the recovery copy. Cancel keeps it for later."), wide_ptr!("Recover Auto Save"),  (32 | 3) as u32 )
        } else {
            6
        };
        if answer == 6 {
            restored = install_plan(read_plan(&raw mut file as *mut u16), wide_ptr!(""), true);
            if (restored as i32) != 0 && (owned as i32) != 0 {
                live = guard;
                guard = null_mut::<c_void>();
                wcscpy(&raw mut app.recovery as *mut u16, &raw mut file as *mut u16);
                app.recovery_revision = (*(&raw mut app.doc.history as *mut Snapshot)
                    .offset(app.doc.current as isize))
                .revision;
            }
        } else if answer == 7
            && native_prompt(
                app.main,
                wide_ptr!("Permanently discard this recovery copy?"),
                wide_ptr!("Recover Auto Save"),
                ((48 | 4) | 256) as u32,
            ) == 6
            && DeleteFileW(&raw mut file as *mut u16) == 0
        {
            notice(wide_ptr!("Windows could not remove the recovery copy."));
        }
        if !guard.is_null() {
            CloseHandle(guard);
        }
        if answer != 7 {
            break 'cycle1;
        }
        startup = true;
    }
    return restored;
}

#[no_mangle]
pub unsafe extern "C" fn manage_archives() {
    let mut file: [u16; 1024] = [0; 1024];
    let mut dir: [u16; 1024] = [0; 1024];
    let mut where_: *mut u16 = &raw mut root as *mut u16;
    if ((*(&raw mut app.path as *mut u16) as i32) != 0
        && (archive_paths(
            &raw mut app.path as *mut u16,
            null_mut::<_SYSTEMTIME>(),
            &raw mut dir as *mut u16,
            &raw mut file as *mut u16,
        ) as i32)
            != 0
        && (folder(&raw mut dir as *mut u16, false) as i32) != 0)
    {
        where_ = &raw mut dir as *mut u16;
    }
    if !folder(&raw mut root as *mut u16, true) || !native_folder(app.main, where_) {
        notice(wide_ptr!("Windows could not open the archive folder."));
    }
}
