use crate::*;
// DWG support uses the same optional Windows installation as the original
// edition. Never search a drawing's folder or the process search path.

#[no_mangle]
pub unsafe extern "C" fn find_converter(exe: *mut u16) -> bool {
    let mut folders: [i32; 2] = [38, 42];
    (*exe.offset(0isize)) = 0u16;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[i32; 2]>() / size_of::<i32>()) as i32)) {
            {
                let mut root: [u16; 260] = [0; 260];
                let mut pattern: [u16; 260] = [0; 260];
                if (SHGetFolderPathW(
                    null_mut::<c_void>(),
                    folders[i as usize],
                    null_mut::<c_void>(),
                    SHGFP_TYPE_CURRENT as u32,
                    &raw mut root as *mut u16,
                ) < 0
                    || swprintf(
                        &raw mut pattern as *mut u16,
                        260usize,
                        wide_ptr!("%ls\\ODA\\ODAFileConverter*"),
                        &raw mut root as *mut u16,
                    ) < 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut entry: _WIN32_FIND_DATAW = zeroed::<_WIN32_FIND_DATAW>();
                let dir: *mut c_void = FindFirstFileW(&raw mut pattern as *mut u16, &raw mut entry);
                if dir == ((-1i32 as i64) as *mut c_void) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                'cycle2: loop {
                    {
                        if (entry.dwFileAttributes & 16u32) == 0 {
                            {
                                if FindNextFileW(dir, &raw mut entry) == 0 {
                                    break;
                                }
                                continue 'cycle2;
                            }
                        }
                        let mut name: [u16; 260] = [0; 260];
                        if (swprintf(
                            &raw mut name as *mut u16,
                            260usize,
                            wide_ptr!("%ls\\ODA\\%ls\\ODAFileConverter.exe"),
                            &raw mut root as *mut u16,
                            &raw mut entry.cFileName as *mut u16,
                        ) < 0)
                        {
                            {
                                if FindNextFileW(dir, &raw mut entry) == 0 {
                                    break;
                                }
                                continue 'cycle2;
                            }
                        }
                        let flags: u32 = GetFileAttributesW(&raw mut name as *mut u16);
                        if flags != (-1i32 as u32)
                            && (flags & 16u32) == 0
                            && _wcsicmp(&raw mut name as *mut u16, exe) > 0
                        {
                            wcscpy(exe, &raw mut name as *mut u16);
                        }
                    }
                    if FindNextFileW(dir, &raw mut entry) == 0 {
                        break;
                    }
                }
                FindClose(dir);
                if (*exe) != 0 {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

// Repaint during conversion without allowing a second command to edit the
// drawing while the first one is still working.

unsafe fn conversion_finished(mut process: *mut c_void) -> bool {
    let start: u64 = GetTickCount64();
    loop {
        let elapsed: u64 = GetTickCount64() - start;
        if elapsed >= 180000u64 {
            return false;
        }
        let result: u32 = MsgWaitForMultipleObjects(
            1u32,
            &raw mut process,
            0,
            (180000u64 - elapsed) as u32,
            (32 | 1) as u32,
        );
        if result == 0u32 + 0u32 {
            return true;
        }
        if result != 0u32 + 0u32 + 1u32 {
            return false;
        }
        let mut msg: tagMSG = tagMSG::default();
        while PeekMessageW(&raw mut msg, null_mut::<c_void>(), 15u32, 15u32, 1u32) != 0 {
            if msg.message == 18u32 {
                PostQuitMessage(msg.wParam as i32);
                return false;
            }
            DispatchMessageW(&raw mut msg);
        }
        while PeekMessageW(&raw mut msg, null_mut::<c_void>(), 256u32, 265u32, 1u32) != 0 {
            if msg.message == 18u32 {
                PostQuitMessage(msg.wParam as i32);
                return false;
            }
            if msg.message == 256u32 && msg.wParam == 27u64 {
                return false;
            }
        }
    }
}

unsafe fn convert(
    exe: *mut u16,
    in_: *mut u16,
    out: *mut u16,
    importing: bool,
    options: *mut Json,
) -> bool {
    const versions: &[*mut i8; 6] = &[
        c"ACAD2018".as_ptr().cast_mut(),
        c"ACAD2013".as_ptr().cast_mut(),
        c"ACAD2010".as_ptr().cast_mut(),
        c"ACAD2007".as_ptr().cast_mut(),
        c"ACAD2004".as_ptr().cast_mut(),
        c"ACAD2000".as_ptr().cast_mut(),
    ];
    let mut version: *mut i8 = versions[0];
    if !importing {
        {
            let mut i: i32 = 1;
            while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                if is(
                    options,
                    c"dwgVersion".as_ptr().cast_mut(),
                    versions[i as usize],
                ) {
                    version = versions[i as usize];
                }
                i += 1;
            }
        }
    }
    let mut command: [u16; 1040] = [0; 1040];
    if (swprintf(
        &raw mut command as *mut u16,
        (((size_of::<[u16; 1040]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("\"%ls\" \"%ls\" \"%ls\" %hs %ls 0 1 *.%ls"),
        exe,
        in_,
        out,
        version,
        if (importing as i32) != 0 {
            wide_ptr!("DXF")
        } else {
            wide_ptr!("DWG")
        },
        if (importing as i32) != 0 {
            wide_ptr!("DWG")
        } else {
            wide_ptr!("DXF")
        },
    ) < 0)
    {
        return false;
    }
    let mut si: _STARTUPINFOW = _STARTUPINFOW {
        cb: (size_of::<_STARTUPINFOW>() as u32),
        dwFlags: 1u32,
        wShowWindow: 0u16,
        ..Default::default()
    };
    let mut pi: _PROCESS_INFORMATION = _PROCESS_INFORMATION::default();
    let job: *mut c_void = CreateJobObjectW(null_mut::<_SECURITY_ATTRIBUTES>(), null_mut::<u16>());
    if job.is_null() {
        return false;
    }
    let mut info: _JOBOBJECT_EXTENDED_LIMIT_INFORMATION =
        zeroed::<_JOBOBJECT_EXTENDED_LIMIT_INFORMATION>();
    info.BasicLimitInformation.LimitFlags = 8192u32;
    let mut ok: bool = (SetInformationJobObject(
        job,
        JobObjectExtendedLimitInformation,
        &raw mut info as *mut c_void,
        (size_of::<_JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32),
    ) != 0
        && CreateProcessW(
            exe,
            &raw mut command as *mut u16,
            null_mut::<_SECURITY_ATTRIBUTES>(),
            null_mut::<_SECURITY_ATTRIBUTES>(),
            0,
            (134217728 | 4) as u32,
            null_mut::<c_void>(),
            out,
            &raw mut si,
            &raw mut pi,
        ) != 0);
    if ok {
        ok = AssignProcessToJobObject(job, pi.hProcess) != 0
            && ResumeThread(pi.hThread) != (-1i32 as u32);
        if ok {
            ok = conversion_finished(pi.hProcess);
        }
        if !ok {
            TerminateProcess(pi.hProcess, 1u32);
            WaitForSingleObject(pi.hProcess, 5000u32);
        }
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    CloseHandle(job);
    return ok;
}

unsafe fn copy_dwg(source: *mut u16, dest: *mut u16) -> bool {
    let in_: *mut c_void = _wfopen(source, wide_ptr!("rb"));
    if in_.is_null() {
        return false;
    }
    let size: i64 = _filelengthi64(_fileno(in_));
    let mut buffer: [u8; 16384] = [0; 16384];
    let mut ok: bool = (size > 6i64
        && size <= ((32u32 * 1024u32 * 1024u32) as i64)
        && fread(
            (&raw mut buffer as *mut u8) as *mut c_void,
            1usize,
            6usize,
            in_,
        ) == 6usize
        && memcmp(
            (&raw mut buffer as *mut u8) as *mut c_void,
            c"AC10".as_ptr().cast_mut() as *mut c_void,
            4usize,
        ) == 0
        && (buffer[4] as i32) >= 48
        && (buffer[4] as i32) <= 57
        && (buffer[5] as i32) >= 48
        && (buffer[5] as i32) <= 57);
    let mut file: FileOutput = FileOutput::default();
    let out: *mut c_void = (if (ok as i32) != 0 {
        begin_output(&raw mut file, dest)
    } else {
        null_mut::<c_void>()
    });
    if !out.is_null() {
        ok = fwrite(
            (&raw mut buffer as *mut u8) as *mut c_void,
            1usize,
            6usize,
            out,
        ) == 6usize;
        {
            let mut left: i64 = size - 6i64;
            while (ok as i32) != 0 && left > 0i64 {
                let n: usize = (if (left > (size_of::<[u8; 16384]>() as i64)) {
                    size_of::<[u8; 16384]>()
                } else {
                    (left as usize)
                });
                ok = fread((&raw mut buffer as *mut u8) as *mut c_void, 1usize, n, in_) == n
                    && fwrite((&raw mut buffer as *mut u8) as *mut c_void, 1usize, n, out) == n;
                left -= n as i64;
            }
        }
    }
    fclose(in_);
    return !out.is_null() && (end_output(&raw mut file, ok) as i32) != 0;
}

// Only remove files in the two new directories. Do not follow junctions.

unsafe fn clear_folder(path: *mut u16) {
    let flags: u32 = GetFileAttributesW(path);
    if flags == (-1i32 as u32) || (flags & 1024u32) != 0 {
        return;
    }
    let mut pattern: [u16; 260] = [0; 260];
    if (swprintf(
        &raw mut pattern as *mut u16,
        260usize,
        wide_ptr!("%ls\\*"),
        path,
    ) < 0)
    {
        return;
    }
    let mut entry: _WIN32_FIND_DATAW = zeroed::<_WIN32_FIND_DATAW>();
    let dir: *mut c_void = FindFirstFileW(&raw mut pattern as *mut u16, &raw mut entry);
    if dir != ((-1i32 as i64) as *mut c_void) {
        loop {
            {
                let mut name: [u16; 260] = [0; 260];
                if (entry.dwFileAttributes & 16u32) == 0
                    && swprintf(
                        &raw mut name as *mut u16,
                        260usize,
                        wide_ptr!("%ls\\%ls"),
                        path,
                        &raw mut entry.cFileName as *mut u16,
                    ) > 0
                {
                    DeleteFileW(&raw mut name as *mut u16);
                }
            }
            if FindNextFileW(dir, &raw mut entry) == 0 {
                break;
            }
        }
        FindClose(dir);
    }
    RemoveDirectoryW(path);
}

unsafe fn exchange(
    exe: *mut u16,
    path: *mut u16,
    parsed: Option<&mut Option<DecodedDxf>>,
    options: *mut Json,
) -> bool {
    let importing = parsed.is_some();
    if exe.is_null() || (*exe) == 0 || path.is_null() || (*path) == 0 {
        return false;
    }
    let mut guid: _GUID = _GUID::default();
    let mut id0: [u16; 40] = [0; 40];
    let mut base: [u16; 260] = [0; 260];
    let mut folder: [u16; 260] = [0; 260];
    let mut in_: [u16; 260] = [0; 260];
    let mut out: [u16; 260] = [0; 260];
    let mut source: [u16; 260] = [0; 260];
    let mut result: [u16; 260] = [0; 260];
    let n: u32 = GetTempPathW(260u32, &raw mut base as *mut u16);
    if (n == 0
        || n >= 260u32
        || CoCreateGuid(&raw mut guid) < 0
        || StringFromGUID2(
            &raw mut guid,
            &raw mut id0 as *mut u16,
            ((size_of::<[u16; 40]>() / size_of::<u16>()) as i32),
        ) == 0
        || swprintf(
            &raw mut folder as *mut u16,
            260usize,
            wide_ptr!("%lsOpenArchitect-%ls"),
            &raw mut base as *mut u16,
            &raw mut id0 as *mut u16,
        ) < 0
        || swprintf(
            &raw mut in_ as *mut u16,
            260usize,
            wide_ptr!("%ls\\in"),
            &raw mut folder as *mut u16,
        ) < 0
        || swprintf(
            &raw mut out as *mut u16,
            260usize,
            wide_ptr!("%ls\\out"),
            &raw mut folder as *mut u16,
        ) < 0
        || swprintf(
            &raw mut source as *mut u16,
            260usize,
            wide_ptr!("%ls\\drawing.%ls"),
            &raw mut in_ as *mut u16,
            if (importing as i32) != 0 {
                wide_ptr!("dwg")
            } else {
                wide_ptr!("dxf")
            },
        ) < 0
        || swprintf(
            &raw mut result as *mut u16,
            260usize,
            wide_ptr!("%ls\\drawing.%ls"),
            &raw mut out as *mut u16,
            if (importing as i32) != 0 {
                wide_ptr!("dxf")
            } else {
                wide_ptr!("dwg")
            },
        ) < 0
        || CreateDirectoryW(
            &raw mut folder as *mut u16,
            null_mut::<_SECURITY_ATTRIBUTES>(),
        ) == 0)
    {
        return false;
    }
    let made_in: bool =
        (CreateDirectoryW(&raw mut in_ as *mut u16, null_mut::<_SECURITY_ATTRIBUTES>()) != 0);
    let made_out: bool =
        (CreateDirectoryW(&raw mut out as *mut u16, null_mut::<_SECURITY_ATTRIBUTES>()) != 0);
    let mut ok: bool = (made_in as i32) != 0 && (made_out as i32) != 0;
    if ok {
        ok = (if (importing as i32) != 0 {
            (copy_dwg(path, &raw mut source as *mut u16) as i32)
        } else {
            (if (flag(options, c"model".as_ptr().cast_mut()) as i32) != 0 {
                (save_model(&raw mut source as *mut u16, options) as i32)
            } else {
                (save_dxf(&raw mut source as *mut u16, options) as i32)
            })
        }) != 0;
    }
    if ok {
        ok = convert(
            exe,
            &raw mut in_ as *mut u16,
            &raw mut out as *mut u16,
            importing,
            options,
        );
    }
    if ok {
        if let Some(parsed) = parsed {
            *parsed = DecodedDxf::read(wide_content(&result));
            ok = parsed.is_some();
        } else {
            ok = copy_dwg(result.as_mut_ptr(), path);
        }
    }
    if made_in {
        clear_folder(&raw mut in_ as *mut u16);
    }
    if made_out {
        clear_folder(&raw mut out as *mut u16);
    }
    RemoveDirectoryW(&raw mut folder as *mut u16);
    return ok;
}

/// # Safety
/// Invoke the selected converter only from the editor thread.
pub(crate) unsafe fn decode_dwg(exe: &DrawingPath, path: &DrawingPath) -> Option<DecodedDxf> {
    let mut result = None;
    // SAFETY: both paths are terminated and owned across conversion. The
    // result comes from the DXF decoder before temporary files are removed.
    unsafe { exchange(exe.as_ptr(), path.as_ptr(), Some(&mut result), null_mut()) };
    result
}

/// # Safety
/// Paths are readable terminated strings. The caller owns the result and
/// releases it once using free_dxf.
#[no_mangle]
pub unsafe extern "C" fn read_dwg(exe: *mut u16, path: *mut u16) -> *mut DxfFile {
    let mut result = None;
    unsafe { exchange(exe, path, Some(&mut result), null_mut()) };
    result.map_or(null_mut(), DecodedDxf::into_native)
}

#[no_mangle]
pub unsafe extern "C" fn save_dwg(exe: *mut u16, path: *mut u16, options: *mut Json) -> bool {
    unsafe { exchange(exe, path, None, options) }
}
