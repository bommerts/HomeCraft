#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(test), no_main)]
#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused,
    unreachable_code,
    static_mut_refs
)]
#[path = "windows.rs"]
mod windows;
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
    if owner == app.main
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
    prepare: *mut c_void,
    draw: *mut c_void,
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
        let pages: i32 = transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut PrintArea, *mut c_void) -> i32,
        >(prepare)(&raw mut area, state);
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
                                && (transmute::<
                                    *mut c_void,
                                    unsafe extern "C" fn(*mut c_void, i32, *mut c_void) -> bool,
                                >(draw)(dc, page, state)
                                    as i32)
                                    != 0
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
        dlg.hwndOwner = app.main;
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
    proc: *mut c_void,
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

unsafe extern "C" fn collect_screen(
    monitor: *mut c_void,
    dc: *mut c_void,
    rect: *mut tagRECT,
    arg: i64,
) -> i32 {
    monitor;
    dc;
    let screens: *mut Screens = arg as *mut Screens;
    if ((*screens).count < ((size_of::<[tagRECT; 64]>() / size_of::<tagRECT>()) as i32)) {
        (*screens).bounds[{
            let old = (*screens).count;
            (*screens).count += 1;
            old
        } as usize] = *rect;
    }
    return 1;
}

#[cfg(not(test))]
#[no_mangle]
pub extern "C" fn wWinMain(
    instance: *mut c_void,
    previous: *mut c_void,
    command: *mut u16,
    show: i32,
) -> i32 {
    previous;
    command;
    SetProcessDpiAwarenessContext(-4i32 as *mut c_void);
    app.instance = instance;
    let mut argc: i32 = 0;
    let argv: *mut *mut u16 = CommandLineToArgvW(GetCommandLineW(), &raw mut argc);
    let path: *mut u16 = file_buffer();
    plan_argument(argc, argv, path);
    LocalFree(argv as *mut c_void);
    let gate: *mut c_void = CreateMutexW(
        null_mut::<_SECURITY_ATTRIBUTES>(),
        0,
        wide_ptr!("Local\\OpenArchitect.Startup"),
    );
    let wait: u32 = if !gate.is_null() {
        WaitForSingleObject(gate, 30000u32)
    } else {
        4294967295u32
    };
    if wait != 0u32 + 0u32 && wait != 128u32 + 0u32 {
        if !gate.is_null() {
            CloseHandle(gate);
        }
        free(path as *mut c_void);
        notice(wide_ptr!(
            "Open Architect could not finish starting. Try opening the drawing again."
        ));
        return 1;
    }
    let peer: *mut c_void = running_editor();
    if !peer.is_null() {
        ReleaseMutex(gate);
        CloseHandle(gate);
        if IsIconic(peer) != 0 {
            ShowWindowAsync(peer, 9);
        }
        SetForegroundWindow(GetLastActivePopup(peer));
        let accepted: bool = forward_drawing(peer, path);
        free(path as *mut c_void);
        if accepted {
            return 0;
        }
        notice(wide_ptr!(
            "The open editor could not accept the request. Finish the current edit and try again."
        ));
        return 1;
    }
    let mut local: [u16; 900] = [0; 900];
    let n: u32 = GetEnvironmentVariableW(
        wide_ptr!("LOCALAPPDATA"),
        &raw mut local as *mut u16,
        (((size_of::<[u16; 900]>() / size_of::<u16>()) as i32) as u32),
    );
    let mut roaming: [u16; 900] = [0; 900];
    let mdir: u32 = GetEnvironmentVariableW(
        wide_ptr!("APPDATA"),
        &raw mut roaming as *mut u16,
        (((size_of::<[u16; 900]>() / size_of::<u16>()) as i32) as u32),
    );
    if !desktop_init(
        instance,
        wide_ptr!("OpenArchitect"),
        (if (n != 0 && n < (((size_of::<[u16; 900]>() / size_of::<u16>()) as i32) as u32)) {
            (&raw mut local as *mut u16)
        } else {
            null_mut::<u16>()
        }),
        (if (mdir != 0 && mdir < (((size_of::<[u16; 900]>() / size_of::<u16>()) as i32) as u32)) {
            (&raw mut roaming as *mut u16)
        } else {
            null_mut::<u16>()
        }),
    ) {
        ReleaseMutex(gate);
        CloseHandle(gate);
        free(path as *mut c_void);
        notice(wide_ptr!(
            "Windows could not initialize the desktop or load the built-in library."
        ));
        return 1;
    }
    let mut screens: Screens = Screens::default();
    EnumDisplayMonitors(
        null_mut::<c_void>(),
        null_mut::<tagRECT>(),
        collect_screen as *mut c_void,
        &raw mut screens as i64,
    );
    let mut start: tagRECT = tagRECT::default();
    let place: *mut Json = get(app.prefs, c"mainWindow".as_ptr().cast_mut());
    let restore: bool = window_placement(
        place,
        &raw mut screens.bounds as *mut tagRECT,
        screens.count,
        &raw mut start,
    );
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
    ReleaseMutex(gate);
    CloseHandle(gate);
    if h.is_null() {
        free(path as *mut c_void);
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
        let saved_dpi: i32 = if (restore as i32) != 0 {
            (clamp(
                number(place, c"dpi".as_ptr().cast_mut(), 96.0f64),
                96.0f64,
                768.0f64,
            ) as i32)
        } else {
            96
        };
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
        if (restore as i32) != 0
            && (flag(place, c"maximized".as_ptr().cast_mut()) as i32) != 0
            && (show == 1 || show == 10)
        {
            3
        } else {
            show
        },
    );
    UpdateWindow(h);
    SetFocus(app.canvas);
    desktop_start(path);
    free(path as *mut c_void);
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
