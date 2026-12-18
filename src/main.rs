#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(test), no_main)]
#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused,
    unreachable_code
)]
#![deny(static_mut_refs)]
#[path = "windows.rs"]
mod windows;
#[cfg(not(test))]
use architect::native_editor as app;
use architect::*;
#[no_mangle]
pub unsafe extern "C" fn native_folder(owner: *mut c_void, path: *mut u16) -> bool {
    return ((ShellExecuteW(
        owner,
        wide_ptr!("open"),
        path,
        null_mut::<u16>(),
        null_mut::<u16>(),
        1,
    ) as i64)
        > 32i64);
}

// Takes ownership of the block, whether or not Windows accepts it.

#[no_mangle]
pub unsafe extern "C" fn native_clipboard(
    owner: *mut c_void,
    format: u32,
    mem: *mut c_void,
) -> bool {
    if mem.is_null() {
        return false;
    }
    if OpenClipboard(owner) != 0 {
        let accepted: bool = EmptyClipboard() != 0 && !SetClipboardData(format, mem).is_null();
        CloseClipboard();
        if accepted {
            return true;
        }
    }
    GlobalFree(mem);
    return false;
}

unsafe fn modal_owner(owner: *mut c_void) -> *mut c_void {
    let active: *mut c_void = GetActiveWindow();
    if owner == app().main.get()
        && !active.is_null()
        && active != owner
        && IsWindowEnabled(owner) == 0
        && GetAncestor(active, 3u32) == owner
    {
        return active;
    }
    return owner;
}

#[no_mangle]
pub unsafe extern "C" fn native_prompt(
    owner: *mut c_void,
    message: *mut u16,
    title: *mut u16,
    flags: u32,
) -> i32 {
    return MessageBoxW(modal_owner(owner), message, title, flags);
}

#[no_mangle]
pub unsafe extern "C" fn native_popup(
    menu: *mut c_void,
    flags: u32,
    x: i32,
    y: i32,
    owner: *mut c_void,
) -> i32 {
    return TrackPopupMenu(menu, flags, x, y, 0, owner, null_mut::<tagRECT>());
}

#[no_mangle]
pub unsafe extern "C" fn native_print(
    owner: *mut c_void,
    name: *mut u16,
    prepare: PreparePrint,
    draw: PrintPage,
    state: *mut c_void,
) -> bool {
    let mut dlg: tagPDW = tagPDW {
        lStructSize: (size_of::<tagPDW>() as u32),
        hwndOwner: modal_owner(owner),
        Flags: (((256 | 8) | 4) | 262144) as u32,
        ..Default::default()
    };
    let mut ok: bool = PrintDlgW(&raw mut dlg) != 0;
    let dc: *mut c_void = dlg.hDC;
    if !ok {
        ok = CommDlgExtendedError() == 0u32;
    } else if dc.is_null() {
        ok = false;
    } else {
        let mut area: PrintArea = PrintArea {
            width: GetDeviceCaps(dc, 8),
            height: GetDeviceCaps(dc, 10),
            dpi_x: GetDeviceCaps(dc, 88),
            dpi_y: GetDeviceCaps(dc, 90),
            paper_width: GetDeviceCaps(dc, 110),
            paper_height: GetDeviceCaps(dc, 111),
            offset_x: GetDeviceCaps(dc, 112),
            offset_y: GetDeviceCaps(dc, 113),
        };
        if area.paper_width <= 0 {
            area.paper_width = area.width;
        }
        if area.paper_height <= 0 {
            area.paper_height = area.height;
        }
        let pages: i32 = prepare(&raw mut area, state);
        ok = pages >= 0;
        if pages > 0 {
            let mut info: _DOCINFOW = _DOCINFOW {
                cbSize: (size_of::<_DOCINFOW>() as i32),
                lpszDocName: name,
                ..Default::default()
            };
            ok = StartDocW(dc, &raw mut info) > 0;
            if ok {
                {
                    let mut page: i32 = 0;
                    while (page < pages && (ok as i32) != 0) {
                        {
                            ok = (StartPage(dc) > 0
                                && (draw(dc, page, state) as i32) != 0
                                && EndPage(dc) > 0);
                        }
                        page += 1;
                    }
                }
                if ok {
                    ok = EndDoc(dc) > 0;
                } else {
                    AbortDoc(dc);
                }
            }
        }
    }
    if !dc.is_null() {
        DeleteDC(dc);
    }
    if !dlg.hDevMode.is_null() {
        GlobalFree(dlg.hDevMode);
    }
    if !dlg.hDevNames.is_null() {
        GlobalFree(dlg.hDevNames);
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn native_file(
    path: *mut u16,
    save: bool,
    ext: *mut u16,
    filter: *mut u16,
) -> bool {
    let mut dlg: tagOFNW = tagOFNW::default();
    dlg.lStructSize = (size_of::<tagOFNW>() as u32);
    dlg.hwndOwner = GetActiveWindow();
    if dlg.hwndOwner.is_null() {
        dlg.hwndOwner = app().main.get();
    }
    dlg.lpstrFilter = filter;
    dlg.lpstrDefExt = ext;
    dlg.lpstrFile = path;
    dlg.nMaxFile = PATH_CHARS as u32;
    dlg.Flags = (((8 | 2048) | 524288) | (if (save as i32) != 0 { 2 } else { 4096 })) as u32;
    return (if (save as i32) != 0 {
        GetSaveFileNameW(&raw mut dlg)
    } else {
        GetOpenFileNameW(&raw mut dlg)
    }) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn native_modal(
    instance: *mut c_void,
    resource: *mut u16,
    owner: *mut c_void,
    proc: DialogProc,
    arg: i64,
) -> i64 {
    return DialogBoxParamW(instance, resource, modal_owner(owner), proc, arg);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Screens {
    pub bounds: [tagRECT; 64],
    pub count: i32,
}
impl Default for Screens {
    fn default() -> Self {
        Self {
            bounds: [Default::default(); 64],
            count: 0,
        }
    }
}

impl Screens {
    fn push(&mut self, rect: tagRECT) {
        if let Some(slot) = self.bounds.get_mut(self.count as usize) {
            *slot = rect;
            self.count += 1;
        }
    }
}

unsafe extern "C" fn collect_screen(
    _: *mut c_void,
    _: *mut c_void,
    rect: *mut tagRECT,
    arg: i64,
) -> i32 {
    // SAFETY: EnumDisplayMonitors passes a live RECT and forwards the
    // address of our Screens value synchronously on the startup thread.
    unsafe { (*(arg as *mut Screens)).push(*rect) };
    1
}

#[test]
fn monitor_list_respects_its_capacity() {
    let mut screens = Screens::default();
    for left in 0..100 {
        screens.push(tagRECT {
            left,
            ..Default::default()
        });
    }
    assert_eq!(screens.count as usize, screens.bounds.len());
    assert_eq!(screens.bounds.last().unwrap().left, 63);
}

// Serializes instance detection and window creation across editor processes.
struct StartupGate(*mut c_void);
impl StartupGate {
    fn acquire() -> Option<Self> {
        // SAFETY: the mutex name is a static wide string. A successful wait
        // gives this thread ownership even if the previous owner exited.
        unsafe {
            let gate = CreateMutexW(null_mut(), 0, wide_ptr!("Local\\OpenArchitect.Startup"));
            if gate.is_null() {
                return None;
            }
            match WaitForSingleObject(gate, 30_000) {
                0 | 128 => Some(Self(gate)),
                _ => {
                    CloseHandle(gate);
                    None
                }
            }
        }
    }
}

impl Drop for StartupGate {
    fn drop(&mut self) {
        // SAFETY: the guard cannot leave the owning thread or be copied.
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

fn startup_path() -> Vec<u16> {
    let mut path = vec![0; DRAWING_PATH_UNITS];
    let mut argc = 0;
    // SAFETY: the argument vector is valid through plan_argument, which
    // copies at most DRAWING_PATH_UNITS units into the owned destination.
    unsafe {
        let argv = CommandLineToArgvW(GetCommandLineW(), &raw mut argc);
        if !argv.is_null() {
            plan_argument(argc, argv, path.as_mut_ptr());
            LocalFree(argv.cast());
        }
    }
    path
}

fn data_folder(name: &str) -> Option<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let value = std::env::var_os(name)?;
    let mut wide: Vec<_> = value.encode_wide().take(900).collect();
    if wide.is_empty() || wide.len() >= 900 {
        return None;
    }
    wide.push(0);
    Some(wide)
}

/// # Safety
/// Called once by the Windows runtime on the UI thread with the process
/// instance handle. This thread exclusively manages the editor globals.
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "system" fn wWinMain(
    instance: *mut c_void,
    _previous: *mut c_void,
    _command: *mut u16,
    show: i32,
) -> i32 {
    if !bind_editor_thread() {
        return 1;
    }
    SetProcessDpiAwarenessContext(-4i32 as *mut c_void);
    app().instance.set(instance);
    let mut path = startup_path();
    let Some(gate) = StartupGate::acquire() else {
        notice(wide_ptr!(
            "Open Architect could not finish starting. Try opening the drawing again."
        ));
        return 1;
    };
    let peer: *mut c_void = running_editor();
    if !peer.is_null() {
        std::mem::drop(gate);
        if IsIconic(peer) != 0 {
            ShowWindowAsync(peer, 9);
        }
        SetForegroundWindow(GetLastActivePopup(peer));
        let accepted: bool = forward_drawing(peer, path.as_mut_ptr());
        if accepted {
            return 0;
        }
        notice(wide_ptr!(
            "The open editor could not accept the request. Finish the current edit and try again."
        ));
        return 1;
    }
    let mut local = data_folder("LOCALAPPDATA");
    let mut roaming = data_folder("APPDATA");
    if !desktop_init(
        instance,
        wide_ptr!("OpenArchitect"),
        local.as_mut().map_or(null_mut(), Vec::as_mut_ptr),
        roaming.as_mut().map_or(null_mut(), Vec::as_mut_ptr),
    ) {
        std::mem::drop(gate);
        notice(wide_ptr!(
            "Windows could not initialize the desktop or load the built-in library."
        ));
        return 1;
    }
    let mut screens: Screens = Screens::default();
    EnumDisplayMonitors(
        null_mut::<c_void>(),
        null_mut::<tagRECT>(),
        collect_screen,
        &raw mut screens as i64,
    );
    let mut start: tagRECT = tagRECT::default();
    let place: *mut Json = get(app().prefs.get(), c"mainWindow".as_ptr().cast_mut());
    let restore: bool = window_placement(
        place,
        &raw mut screens.bounds as *mut tagRECT,
        screens.count,
        &raw mut start,
    );
    // Window creation runs message handlers that can replace preferences.
    // Keep the placement values, never the borrowed JSON node, across it.
    let saved_dpi = if restore {
        clamp(number(place, c"dpi".as_ptr().cast_mut(), 96.0), 96.0, 768.0) as i32
    } else {
        96
    };
    let maximized = restore && flag(place, c"maximized".as_ptr().cast_mut());
    let h: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("OpenArchitect"),
        wide_ptr!("Open Architect"),
        ((((((0 | 12582912) | 524288) | 262144) | 131072) | 65536) | 33554432) as u32,
        if (restore as i32) != 0 {
            start.left
        } else {
            (2147483648u32 as i32)
        },
        if (restore as i32) != 0 {
            start.top
        } else {
            (2147483648u32 as i32)
        },
        if (restore as i32) != 0 {
            (start.right - start.left)
        } else {
            1320
        },
        if (restore as i32) != 0 {
            (start.bottom - start.top)
        } else {
            860
        },
        null_mut::<c_void>(),
        null_mut::<c_void>(),
        instance,
        null_mut::<c_void>(),
    );
    std::mem::drop(gate);
    if h.is_null() {
        desktop_dispose();
        return 1;
    }
    let mut info: tagMONITORINFO = tagMONITORINFO {
        cbSize: (size_of::<tagMONITORINFO>() as u32),
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromWindow(h, 2u32), &raw mut info) != 0 {
        if !restore && GetWindowRect(h, &raw mut start) != 0 {
            start.right = start.left + 1320;
            start.bottom = start.top + 860;
        }
        let r: tagRECT = desktop_bounds(start, saved_dpi, ui_dpi(), info.rcWork);
        SetWindowPos(
            h,
            null_mut::<c_void>(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            (16 | 4) as u32,
        );
        fit_plan();
    }
    ShowWindow(
        h,
        if maximized && matches!(show, 1 | 10) {
            3
        } else {
            show
        },
    );
    UpdateWindow(h);
    SetFocus(app().canvas.get());
    desktop_start(path.as_mut_ptr());
    std::mem::drop(path);
    let mut m: tagMSG = tagMSG::default();
    'cycle1: loop {
        desktop_requests();
        if GetMessageW(&raw mut m, null_mut::<c_void>(), 0u32, 0u32) <= 0 {
            break 'cycle1;
        }
        if !desktop_input(&raw mut m) {
            TranslateMessage(&raw mut m);
            DispatchMessageW(&raw mut m);
        }
    }
    desktop_dispose();
    return 0;
}
