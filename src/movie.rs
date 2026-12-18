use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Movie {
    pub path: [u16; 32768],
    pub temp: [u16; 32768],
    pub writer: *mut IMFSinkWriter,
    pub webm: *mut WebM,
    pub stream: *mut IMFByteStream,
    pub track: u32,
    pub width: i32,
    pub height: i32,
    pub fps: i32,
    pub frame: i32,
    pub startup: bool,
    pub com: bool,
    pub created: bool,
}
unsafe fn media_format(type_: *mut IMFMediaType, m: *mut Movie, codec: *mut _GUID) -> bool {
    return (transmute::<
        *mut c_void,
        unsafe extern "C" fn(*mut IMFMediaType, *mut _GUID, *mut _GUID) -> i32,
    >((*(*type_).lpVtbl).SetGUID)(
        type_, &raw mut MF_MT_MAJOR_TYPE, &raw mut MFMediaType_Video
    ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFMediaType, *mut _GUID, *mut _GUID) -> i32,
        >((*(*type_).lpVtbl).SetGUID)(type_, &raw mut MF_MT_SUBTYPE, codec)
            >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFMediaType, *mut _GUID, u32) -> i32,
        >((*(*type_).lpVtbl).SetUINT32)(
            type_,
            &raw mut MF_MT_INTERLACE_MODE,
            MFVideoInterlace_Progressive as u32,
        ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFMediaType, *mut _GUID, u64) -> i32,
        >((*(*type_).lpVtbl).SetUINT64)(
            type_,
            &raw mut MF_MT_FRAME_SIZE,
            ((((*m).width as u64) << 32) | (((*m).height as u32) as u64)),
        ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFMediaType, *mut _GUID, u64) -> i32,
        >((*(*type_).lpVtbl).SetUINT64)(
            type_,
            &raw mut MF_MT_FRAME_RATE,
            ((((*m).fps as u64) << 32) | 1u64),
        ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFMediaType, *mut _GUID, u64) -> i32,
        >((*(*type_).lpVtbl).SetUINT64)(
            type_, &raw mut MF_MT_PIXEL_ASPECT_RATIO, 4294967297u64
        ) >= 0);
}

#[no_mangle]
pub unsafe extern "C" fn video_bitrate(w: i32, h: i32, fps: i32, quality: *mut i8) -> u32 {
    let key: *mut i8 = if !quality.is_null() {
        quality
    } else {
        c"".as_ptr().cast_mut()
    };
    let bpp: f64 = if strcmp(key, c"low".as_ptr().cast_mut()) == 0 {
        0.04f64
    } else {
        (if strcmp(key, c"medium".as_ptr().cast_mut()) == 0 {
            0.07f64
        } else {
            (if strcmp(key, c"max".as_ptr().cast_mut()) == 0 {
                0.18f64
            } else {
                0.11f64
            })
        })
    };
    return round(clamp(
        (w as f64) * (h as f64) * (fps as f64) * bpp,
        1000000.0f64,
        80000000.0f64,
    )) as u32;
}

unsafe fn webm_name(name: *mut u16) -> bool {
    let ext: *mut u16 = wcsrchr(name, 46u16);
    return !ext.is_null() && _wcsicmp(ext, wide_ptr!(".webm")) == 0;
}

#[no_mangle]
pub unsafe extern "C" fn movie_begin(
    path: *mut u16,
    width: i32,
    height: i32,
    fps: i32,
    quality: *mut i8,
) -> *mut Movie {
    if path.is_null()
        || (*path) == 0
        || wcslen(path) > 32720usize
        || width < 64
        || height < 64
        || width > 4096
        || height > 4096
        || width * height > 4096 * 2304
        || ((width | height) & 1) != 0
        || fps < 1
        || fps > 60
    {
        return null_mut::<Movie>();
    }
    let m: *mut Movie = (calloc(1usize, size_of::<Movie>()) as *mut Movie);
    if m.is_null() {
        return null_mut::<Movie>();
    }
    if !saving_name(path, &raw mut (*m).temp as *mut u16) {
        free(m as *mut c_void);
        return null_mut::<Movie>();
    }
    wcscpy(&raw mut (*m).path as *mut u16, path);
    let webm: bool = webm_name(path);
    wcscat(
        &raw mut (*m).temp as *mut u16,
        if (webm as i32) != 0 {
            wide_ptr!(".webm")
        } else {
            wide_ptr!(".mp4")
        },
    );
    (*m).width = width;
    (*m).height = height;
    (*m).fps = fps;
    let init: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_MULTITHREADED as u32);
    (*m).com = init >= 0;
    (*m).startup = ((((*m).com as i32) != 0 || init == (2147549446u32 as i32))
        && MFStartup((((2 << 16) | 112) as u32), 0u32) >= 0);
    let mut out: *mut IMFMediaType = null_mut::<IMFMediaType>();
    let mut in_: *mut IMFMediaType = null_mut::<IMFMediaType>();
    (*m).created = ((*m).startup as i32) != 0
        && MFCreateFile(
            MF_ACCESSMODE_READWRITE,
            MF_OPENMODE_FAIL_IF_EXIST,
            MF_FILEFLAGS_NONE,
            &raw mut (*m).temp as *mut u16,
            &raw mut (*m).stream,
        ) >= 0;
    let mut ok: bool = (((*m).created as i32) != 0
        && MFCreateMediaType(&raw mut out) >= 0
        && (media_format(
            out,
            m,
            if (webm as i32) != 0 {
                (&raw mut MFVideoFormat_VP90)
            } else {
                (&raw mut MFVideoFormat_H264)
            },
        ) as i32)
            != 0
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaType, *mut _GUID, u32) -> i32>(
            (*(*out).lpVtbl).SetUINT32,
        )(
            out,
            &raw mut MF_MT_AVG_BITRATE,
            video_bitrate(width, height, fps, quality),
        ) >= 0
        && MFCreateMediaType(&raw mut in_) >= 0
        && (media_format(in_, m, &raw mut MFVideoFormat_NV12) as i32) != 0);
    if (ok as i32) != 0 && (webm as i32) != 0 {
        (*m).webm = webm_begin((*m).stream, in_, out, width, height, fps);
        ok = ((*m).webm != (null_mut::<c_void>() as *mut WebM));
    } else if ok {
        ok = (MFCreateSinkWriterFromURL(
            &raw mut (*m).temp as *mut u16,
            (*m).stream,
            null_mut::<IMFAttributes>(),
            &raw mut (*m).writer,
        ) >= 0
            && transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut IMFSinkWriter, *mut IMFMediaType, *mut u32) -> i32,
            >((*(*(*m).writer).lpVtbl).AddStream)(
                (*m).writer, out, &raw mut (*m).track
            ) >= 0
            && transmute::<
                *mut c_void,
                unsafe extern "C" fn(
                    *mut IMFSinkWriter,
                    u32,
                    *mut IMFMediaType,
                    *mut IMFAttributes,
                ) -> i32,
            >((*(*(*m).writer).lpVtbl).SetInputMediaType)(
                (*m).writer,
                (*m).track,
                in_,
                null_mut::<IMFAttributes>(),
            ) >= 0
            && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSinkWriter) -> i32>(
                (*(*(*m).writer).lpVtbl).BeginWriting,
            )((*m).writer)
                >= 0);
    }
    if !in_.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaType) -> u32>(
            (*(*in_).lpVtbl).Release,
        )(in_);
    }
    if !out.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaType) -> u32>(
            (*(*out).lpVtbl).Release,
        )(out);
    }
    if !ok {
        movie_end(m, false);
        return null_mut::<Movie>();
    }
    return m;
}

/* Limited-range BT.601 with one averaged UV pair per 2x2 block. */

unsafe fn nv12(dst: *mut u8, src: *mut u32, w: i32, h: i32) {
    let mut uv: *mut u8 = dst.offset((w * h) as isize);
    {
        let mut y: i32 = 0;
        while y < h {
            {
                let mut x: i32 = 0;
                while x < w {
                    {
                        let mut rr: i32 = 0;
                        let mut gg: i32 = 0;
                        let mut bb: i32 = 0;
                        {
                            let mut k: i32 = 0;
                            while k < 4 {
                                {
                                    let i: i32 = (y + k / 2) * w + x + (k & 1);
                                    let p: u32 = *src.offset(i as isize);
                                    let r: i32 = ((p >> 16) & 255u32) as i32;
                                    let g: i32 = ((p >> 8) & 255u32) as i32;
                                    let b: i32 = (p & 255u32) as i32;
                                    (*dst.offset(i as isize)) =
                                        (16 + ((66 * r + 129 * g + 25 * b + 128) >> 8)) as u8;
                                    rr += r;
                                    gg += g;
                                    bb += b;
                                }
                                k += 1;
                            }
                        }
                        (*{
                            let place = &raw mut uv;
                            let old = *place;
                            *place = (*place).add(1);
                            old
                        }) = (128 + ((((-38i32) * rr - 74 * gg) + 112 * bb + 512) >> 10)) as u8;
                        (*{
                            let place = &raw mut uv;
                            let old = *place;
                            *place = (*place).add(1);
                            old
                        }) = (128 + (((112 * rr - 94 * gg - 18 * bb) + 512) >> 10)) as u8;
                    }
                    x += 2;
                }
            }
            y += 2;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn movie_frame(m: *mut Movie, pixels: *mut u32) -> bool {
    if m.is_null() || pixels.is_null() {
        return false;
    }
    let mut buffer: *mut IMFMediaBuffer = null_mut::<IMFMediaBuffer>();
    let mut sample: *mut IMFSample = null_mut::<IMFSample>();
    let mut dst: *mut u8 = null_mut::<u8>();
    let size: u32 = (((*m).width * (*m).height * 3) / 2) as u32;
    let start: i64 = (((*m).frame as i64) * 10000000i64) / ((*m).fps as i64);
    let end: i64 = ((((*m).frame + 1) as i64) * 10000000i64) / ((*m).fps as i64);
    let mut bytes: u64 = 0u64;
    let mut ok: bool = (*m).frame < 18000
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFByteStream, *mut u64) -> i32>(
            (*(*(*m).stream).lpVtbl).GetLength,
        )((*m).stream, &raw mut bytes)
            >= 0
        && bytes < 512u64 * 1024u64 * 1024u64
        && MFCreateMemoryBuffer(size, &raw mut buffer) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFMediaBuffer, *mut *mut u8, *mut u32, *mut u32) -> i32,
        >((*(*buffer).lpVtbl).Lock)(
            buffer, &raw mut dst, null_mut::<u32>(), null_mut::<u32>()
        ) >= 0;
    if ok {
        nv12(dst, pixels, (*m).width, (*m).height);
        ok = (transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaBuffer) -> i32>(
            (*(*buffer).lpVtbl).Unlock,
        )(buffer)
            >= 0
            && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaBuffer, u32) -> i32>(
                (*(*buffer).lpVtbl).SetCurrentLength,
            )(buffer, size)
                >= 0
            && MFCreateSample(&raw mut sample) >= 0
            && transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut IMFSample, *mut IMFMediaBuffer) -> i32,
            >((*(*sample).lpVtbl).AddBuffer)(sample, buffer)
                >= 0
            && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSample, i64) -> i32>(
                (*(*sample).lpVtbl).SetSampleTime,
            )(sample, start)
                >= 0
            && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSample, i64) -> i32>(
                (*(*sample).lpVtbl).SetSampleDuration,
            )(sample, end - start)
                >= 0
            && (if !(*m).webm.is_null() {
                (webm_push((*m).webm, sample) as i32)
            } else {
                ((transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut IMFSinkWriter, u32, *mut IMFSample) -> i32,
                >((*(*(*m).writer).lpVtbl).WriteSample)(
                    (*m).writer, (*m).track, sample
                ) >= 0) as i32)
            }) != 0);
    }
    if !sample.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSample) -> u32>(
            (*(*sample).lpVtbl).Release,
        )(sample);
    }
    if !buffer.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaBuffer) -> u32>(
            (*(*buffer).lpVtbl).Release,
        )(buffer);
    }
    if ok {
        (*m).frame += 1;
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn movie_end(m: *mut Movie, save: bool) -> bool {
    if m.is_null() {
        return false;
    }
    let mut ok: bool = ((if !(*m).webm.is_null() {
        (webm_end((*m).webm, save) as i32)
    } else {
        (((save as i32) != 0
            && (*m).frame != 0
            && !(*m).writer.is_null()
            && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSinkWriter) -> i32>(
                (*(*(*m).writer).lpVtbl).Finalize,
            )((*m).writer)
                >= 0) as i32)
    }) != 0);
    if !(*m).writer.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSinkWriter) -> u32>(
            (*(*(*m).writer).lpVtbl).Release,
        )((*m).writer);
    }
    if !(*m).stream.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFByteStream) -> i32>(
            (*(*(*m).stream).lpVtbl).Close,
        )((*m).stream);
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFByteStream) -> u32>(
            (*(*(*m).stream).lpVtbl).Release,
        )((*m).stream);
    }
    if (*m).startup {
        MFShutdown();
    }
    if (*m).com {
        CoUninitialize();
    }
    if (*m).created {
        let mut data: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
        ok = ((ok as i32) != 0
            && GetFileAttributesExW(
                &raw mut (*m).temp as *mut u16,
                GetFileExInfoStandard,
                &raw mut data as *mut c_void,
            ) != 0
            && data.nFileSizeHigh == 0
            && data.nFileSizeLow > 0u32
            && (data.nFileSizeLow as u64) <= 512u64 * 1024u64 * 1024u64
            && MoveFileExW(
                &raw mut (*m).temp as *mut u16,
                &raw mut (*m).path as *mut u16,
                (1 | 8) as u32,
            ) != 0);
        if !ok {
            DeleteFileW(&raw mut (*m).temp as *mut u16);
        }
    }
    free(m as *mut c_void);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct LiveVideo {
    pub movie: *mut Movie,
    pub frame: *mut u32,
    pub readback: *mut u32,
    pub capacity: usize,
    pub start: u64,
    pub paused_at: u64,
    pub frames: i32,
    pub manual_frames: i32,
    pub width: i32,
    pub height: i32,
    pub fps: i32,
    pub paused: bool,
    pub manual: bool,
    pub failed: bool,
    pub full: bool,
}
static mut recording: LiveVideo = unsafe { zeroed::<LiveVideo>() };
#[no_mangle]
pub unsafe extern "C" fn recording_active() -> bool {
    return (recording.movie != (null_mut::<c_void>() as *mut Movie));
}

#[no_mangle]
pub unsafe extern "C" fn recording_paused() -> bool {
    return recording.paused;
}

#[no_mangle]
pub unsafe extern "C" fn recording_count() -> i32 {
    return recording.frames;
}

unsafe fn record_quality(
    path: *mut u16,
    width: i32,
    height: i32,
    fps: i32,
    now: u64,
    quality: *mut i8,
) -> bool {
    if (recording_active() as i32) != 0 || path.is_null() || (*path) == 0 {
        return false;
    }
    let m: *mut Movie = movie_begin(path, width, height, fps, quality);
    if m.is_null() {
        return false;
    }
    recording = LiveVideo {
        movie: m,
        start: now,
        width: width,
        height: height,
        fps: fps,
        ..zeroed()
    };
    recording.frame = (calloc((width as usize) * (height as usize), size_of::<u32>()) as *mut u32);
    if (recording.frame.is_null()
        || (!app.main.is_null()
            && SetTimer(
                app.main,
                4u64,
                fmax(10.0f64, (1000 / fps) as f64) as u32,
                null_mut::<c_void>(),
            ) == 0))
    {
        recording_end(false);
        return false;
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn recording_start(
    path: *mut u16,
    width: i32,
    height: i32,
    fps: i32,
    now: u64,
) -> bool {
    return record_quality(path, width, height, fps, now, c"high".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn recording_end(save: bool) -> bool {
    let r: *mut LiveVideo = &raw mut recording;
    if (*r).movie.is_null() {
        return false;
    }
    if !app.main.is_null() {
        KillTimer(app.main, 4u64);
    }
    let m: *mut Movie = (*r).movie;
    let failed: bool = (*r).failed;
    free((*r).frame as *mut c_void);
    free((*r).readback as *mut c_void);
    (*r) = zeroed::<LiveVideo>();
    return movie_end(m, (save as i32) != 0 && !failed);
}

#[no_mangle]
pub unsafe extern "C" fn recording_pause(now: u64) {
    let r: *mut LiveVideo = &raw mut recording;
    if (*r).movie.is_null() {
        return;
    }
    if !(*r).paused {
        (*r).paused_at = now;
    } else if now >= (*r).paused_at {
        (*r).start += now - (*r).paused_at;
    }
    (*r).paused = !(*r).paused;
}

unsafe fn frames_due(now: u64) -> i32 {
    let r: *mut LiveVideo = &raw mut recording;
    if (*r).movie.is_null() || ((*r).full as i32) != 0 || ((*r).failed as i32) != 0 {
        return 0;
    }
    if (*r).paused {
        return if ((*r).manual as i32) != 0 { 1 } else { 0 };
    }
    let elapsed: u64 = if now > (*r).start {
        (now - (*r).start)
    } else {
        0u64
    };
    let timed: i32 = if elapsed >= 300000u64 {
        (300 * (*r).fps)
    } else {
        ((((elapsed * ((*r).fps as u64)) / 1000u64) as i32) + 1)
    };
    let target: i32 = fmin(
        (timed + (*r).manual_frames + (if ((*r).manual as i32) != 0 { 1 } else { 0 })) as f64,
        (300 * (*r).fps) as f64,
    ) as i32;
    return clamp((target - (*r).frames) as f64, 0.0f64, (*r).fps as f64) as i32;
}

#[no_mangle]
pub unsafe extern "C" fn recording_frame(
    data: *mut u32,
    width: i32,
    height: i32,
    gl_order: bool,
    now: u64,
) -> bool {
    let r: *mut LiveVideo = &raw mut recording;
    if (*r).movie.is_null()
        || data.is_null()
        || width <= 0
        || height <= 0
        || width > 16384
        || height > 16384
    {
        return false;
    }
    let mut pending: i32 = frames_due(now);
    if pending == 0 {
        return !(*r).failed;
    }
    if (*r).manual {
        (*r).manual = false;
        (*r).manual_frames += 1;
    }
    let scale: f64 = fmin(
        ((*r).width as f64) / (width as f64),
        ((*r).height as f64) / (height as f64),
    );
    let w: i32 = fmax(1.0f64, round((width as f64) * scale)) as i32;
    let h: i32 = fmax(1.0f64, round((height as f64) * scale)) as i32;
    let x0: i32 = ((*r).width - w) / 2;
    let y0: i32 = ((*r).height - h) / 2;
    if w != (*r).width || h != (*r).height {
        memset(
            (*r).frame as *mut c_void,
            0,
            (((*r).width as usize) * ((*r).height as usize) * size_of::<u32>()),
        );
    }
    {
        let mut y: i32 = 0;
        while y < h {
            {
                let sy: i32 = ((((y as f64) + 0.5f64) * (height as f64)) / (h as f64)) as i32;
                let src: *mut u32 = data.offset(
                    (((if (gl_order as i32) != 0 {
                        (height - sy - 1)
                    } else {
                        sy
                    }) as usize)
                        * (width as usize)) as isize,
                );
                let dst: *mut u32 = (*r)
                    .frame
                    .offset((((y0 + y) as usize) * ((*r).width as usize)) as isize)
                    .offset(x0 as isize);
                {
                    let mut x: i32 = 0;
                    while x < w {
                        {
                            let c: u32 = *src.offset(
                                (((((x as f64) + 0.5f64) * (width as f64)) / (w as f64)) as i32)
                                    as isize,
                            );
                            (*dst.offset(x as isize)) = (if (gl_order as i32) != 0 {
                                ((((c & 255u32) << 16) | (c & 65280u32)) | ((c >> 16) & 255u32))
                            } else {
                                c
                            });
                        }
                        x += 1;
                    }
                }
            }
            y += 1;
        }
    }
    while {
        let place = &raw mut pending;
        let old = *place;
        *place -= 1;
        old
    } > 0
        && !(*r).full
    {
        if !movie_frame((*r).movie, (*r).frame) {
            (*r).failed = true;
            return false;
        }
        (*r).frames += 1;
        (*r).full = (*r).frames >= 300 * (*r).fps;
        if !(*r).full && ((*r).frames % (*r).fps) == 0 {
            let mut bytes: u64 = 0u64;
            if (transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFByteStream, *mut u64) -> i32>(
                (*(*(*(*r).movie).stream).lpVtbl).GetLength,
            )((*(*r).movie).stream, &raw mut bytes)
                >= 0
                && bytes >= 512u64 * 1024u64 * 1024u64 - ((24 * 1024 * 1024) as u64))
            {
                (*r).full = true;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn recording_draw() {
    let r: *mut LiveVideo = &raw mut recording;
    let now: u64 = GetTickCount64();
    if frames_due(now) == 0 || app.width <= 0 || app.height <= 0 {
        return;
    }
    let n: usize = (app.width as usize) * (app.height as usize);
    if n > 16777216usize {
        (*r).failed = true;
        return;
    }
    if (*r).capacity < n {
        (*r).readback = (resize((*r).readback as *mut c_void, n * size_of::<u32>()) as *mut u32);
        (*r).capacity = n;
    }
    glReadPixels(
        0,
        0,
        app.width,
        app.height,
        6408u32,
        5121u32,
        (*r).readback as *mut c_void,
    );
    if glGetError() != 0u32 || !recording_frame((*r).readback, app.width, app.height, true, now) {
        (*r).failed = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn recording_finish() {
    if !recording_active() {
        return;
    }
    let full: bool = recording.full;
    if !recording_end(true) {
        notice(wide_ptr!(
            "Windows could not finish the recording. The destination was left unchanged."
        ));
    } else if full {
        notice(wide_ptr!(
            "The recording reached its time or size limit and was saved."
        ));
    }
    update_ui();
}

#[no_mangle]
pub unsafe extern "C" fn recording_clock(now: u64) {
    if !recording_active() {
        return;
    }
    if (recording.failed as i32) != 0 || (recording.full as i32) != 0 {
        recording_finish();
        return;
    }
    if frames_due(now) != 0 {
        redraw();
    }
    if !app.status.is_null() {
        let mut text0: [u16; 96] = [0; 96];
        let seconds: i32 = recording.frames / recording.fps;
        swprintf(
            &raw mut text0 as *mut u16,
            (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("  %ls   %02d:%02d    %d frames"),
            if (recording.paused as i32) != 0 {
                wide_ptr!("Recording paused")
            } else {
                wide_ptr!("Recording")
            },
            seconds / 60,
            seconds % 60,
            recording.frames,
        );
        SetWindowTextW(app.status, &raw mut text0 as *mut u16);
    }
}

#[no_mangle]
pub unsafe extern "C" fn video_dimensions(
    opt: *mut Json,
    view_width: i32,
    view_height: i32,
) -> bool {
    let mut w: i32 = 1920;
    let mut h: i32 = 1080;
    if opt.is_null() || (*opt).kind != OBJECT {
        return false;
    }
    if is(
        opt,
        c"size".as_ptr().cast_mut(),
        c"view".as_ptr().cast_mut(),
    ) {
        w = fmax(64.0f64, ((view_width / 2) * 2) as f64) as i32;
        h = fmax(64.0f64, ((view_height / 2) * 2) as f64) as i32;
    } else if is(
        opt,
        c"size".as_ptr().cast_mut(),
        c"720p".as_ptr().cast_mut(),
    ) {
        w = 1280;
        h = 720;
    } else if is(
        opt,
        c"size".as_ptr().cast_mut(),
        c"2160p".as_ptr().cast_mut(),
    ) {
        w = 3840;
        h = 2160;
    } else if is(
        opt,
        c"size".as_ptr().cast_mut(),
        c"custom".as_ptr().cast_mut(),
    ) {
        let x: f64 = num(opt, c"width".as_ptr().cast_mut());
        let y: f64 = num(opt, c"height".as_ptr().cast_mut());
        if x < 64.0f64
            || y < 64.0f64
            || x > 4096.0f64
            || y > 4096.0f64
            || x != floor(x)
            || y != floor(y)
        {
            return false;
        }
        w = x as i32;
        h = y as i32;
    } else if !is(
        opt,
        c"size".as_ptr().cast_mut(),
        c"1080p".as_ptr().cast_mut(),
    ) && (*text(opt, c"size".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    if w > 4096 || h > 4096 || w * h > 4096 * 2304 || ((w | h) & 1) != 0 {
        return false;
    }
    setnum(opt, c"width".as_ptr().cast_mut(), w as f64);
    setnum(opt, c"height".as_ptr().cast_mut(), h as f64);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn video_filename(name: *mut u16, title: *mut i8, webm: bool) {
    media_filename(
        name,
        title,
        if (webm as i32) != 0 {
            wide_ptr!(".webm")
        } else {
            wide_ptr!(".mp4")
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn video_path(path: *mut u16, opt: *mut Json, title: *mut i8) -> bool {
    let webm: bool = is(
        opt,
        c"format".as_ptr().cast_mut(),
        c"webm".as_ptr().cast_mut(),
    );
    video_filename(path, title, webm);
    return select_file(
        path,
        true,
        if (webm as i32) != 0 {
            wide_ptr!("webm")
        } else {
            wide_ptr!("mp4")
        },
        if (webm as i32) != 0 {
            wide_ptr!("VP9 video (*.webm)\0*.webm\0")
        } else {
            wide_ptr!("H.264 video (*.mp4)\0*.mp4\0")
        },
    );
}

unsafe fn valid_custom(n: f64) -> bool {
    return (n >= 64.0f64 && n <= 4096.0f64 && n == floor(n) && ((n as i32) & 1) == 0);
}

unsafe fn video_defaults(opt: *mut Json, vp9: bool) {
    let saved: *mut Json = get(app.prefs, c"video".as_ptr().cast_mut());
    let mut size: *mut i8 = text(saved, c"size".as_ptr().cast_mut());
    let mut quality: *mut i8 = text(saved, c"quality".as_ptr().cast_mut());
    if !(strcmp(size, c"view".as_ptr().cast_mut()) == 0)
        && !(strcmp(size, c"720p".as_ptr().cast_mut()) == 0)
        && !(strcmp(size, c"2160p".as_ptr().cast_mut()) == 0)
        && !(strcmp(size, c"custom".as_ptr().cast_mut()) == 0)
    {
        size = c"1080p".as_ptr().cast_mut();
    }
    if !(strcmp(quality, c"low".as_ptr().cast_mut()) == 0)
        && !(strcmp(quality, c"medium".as_ptr().cast_mut()) == 0)
        && !(strcmp(quality, c"max".as_ptr().cast_mut()) == 0)
    {
        quality = c"high".as_ptr().cast_mut();
    }
    let fps: f64 = num(saved, c"fps".as_ptr().cast_mut());
    let mut width: f64 = num(saved, c"width".as_ptr().cast_mut());
    let mut height: f64 = num(saved, c"height".as_ptr().cast_mut());
    if !valid_custom(width) || !valid_custom(height) || width * height > ((4096 * 2304) as f64) {
        width = 1920.0f64;
        height = 1080.0f64;
    }
    setstr(opt, c"size".as_ptr().cast_mut(), size);
    setstr(opt, c"quality".as_ptr().cast_mut(), quality);
    setstr(
        opt,
        c"format".as_ptr().cast_mut(),
        if (vp9 as i32) != 0
            && (is(
                saved,
                c"format".as_ptr().cast_mut(),
                c"webm".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            c"webm".as_ptr().cast_mut()
        } else {
            c"mp4".as_ptr().cast_mut()
        },
    );
    setnum(opt, c"width".as_ptr().cast_mut(), width);
    setnum(opt, c"height".as_ptr().cast_mut(), height);
    setnum(
        opt,
        c"fps".as_ptr().cast_mut(),
        if fps >= 1.0f64 && fps <= 60.0f64 && floor(fps) == fps {
            fps
        } else {
            30.0f64
        },
    );
    setnum(opt, c"duration".as_ptr().cast_mut(), 10.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn video_options(opt: *mut Json, cmd: i32) -> bool {
    let vp9: bool = webm_available();
    video_defaults(opt, vp9);
    let mut fields: [Setting; 12] = {
        let mut values = [zeroed::<Setting>(); 12];
        values[0] = Setting { page: wide_ptr!("Video"), path: c"size".as_ptr().cast_mut(), label: wide_ptr!("Frame size"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"view=Same as 3D view|720p=HD 1280 x 720|1080p=Full HD 1920 x 1080|2160p=4K UHD 3840 x 2160|custom=Custom size".as_ptr().cast_mut(), ..zeroed() };
        values[1] = Setting {
            page: wide_ptr!("Video"),
            path: c"fps".as_ptr().cast_mut(),
            label: wide_ptr!("Frames per second"),
            type_: INTEGER,
            initial: 30.0f64,
            min: 1.0f64,
            max: 60.0f64,
            ..zeroed()
        };
        values[2] = Setting {
            page: wide_ptr!("Video"),
            path: c"quality".as_ptr().cast_mut(),
            label: wide_ptr!("Quality"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"low=Low (small file)|medium=Medium|high=High|max=Maximum"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
        values[3] = Setting {
            page: wide_ptr!("Video"),
            path: c"format".as_ptr().cast_mut(),
            label: wide_ptr!("Format"),
            type_: if (vp9 as i32) != 0 {
                CHOICE
            } else {
                READ_FIELD
            },
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (vp9 as i32) != 0 {
                c"mp4=MP4 (H.264)|webm=WebM (VP9)".as_ptr().cast_mut()
            } else {
                c"MP4 (H.264)".as_ptr().cast_mut()
            },
            ..zeroed()
        };
        values[4] = Setting {
            page: wide_ptr!("Video"),
            path: c"_limit".as_ptr().cast_mut(),
            label: wide_ptr!("Recording limit"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"5 minutes or 512 MB".as_ptr().cast_mut(),
            ..zeroed()
        };
        values
    };
    let mut n: i32 = 5;
    if cmd == ORBIT_FILE {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Video"),
            path: c"duration".as_ptr().cast_mut(),
            label: wide_ptr!("Duration (seconds)"),
            type_: REAL_VALUE,
            initial: 10.0f64,
            min: 0.1f64,
            max: 300.0f64,
            ..zeroed()
        };
    }
    if cmd != WALK_RECORD {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Video"),
            path: c"exposure".as_ptr().cast_mut(),
            label: wide_ptr!("Exposure"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -10i32 as f64,
            max: 10.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Custom size"),
        path: c"_help".as_ptr().cast_mut(),
        label: wide_ptr!("Frame size"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Choose Custom size on the Video page".as_ptr().cast_mut(),
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Custom size"),
        path: c"width".as_ptr().cast_mut(),
        label: wide_ptr!("Width in pixels (even)"),
        type_: INTEGER,
        initial: 1920.0f64,
        min: 64.0f64,
        max: 4096.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Custom size"),
        path: c"height".as_ptr().cast_mut(),
        label: wide_ptr!("Height in pixels (even)"),
        type_: INTEGER,
        initial: 1080.0f64,
        min: 64.0f64,
        max: 4096.0f64,
        ..zeroed()
    };
    let mut ui: Inspector = Inspector {
        title: if cmd == ORBIT_FILE {
            wide_ptr!("Orbit Video")
        } else {
            wide_ptr!("Record Walkthrough")
        },
        target: opt,
        fields: &raw mut fields as *mut Setting,
        count: n,
        ..zeroed()
    };
    let mut width: f64 = 0.0;
    let mut height: f64 = 0.0;
    'cycle1: loop {
        if !inspect_settings(&raw mut ui) {
            return false;
        }
        width = num(opt, c"width".as_ptr().cast_mut());
        height = num(opt, c"height".as_ptr().cast_mut());
        if video_dimensions(opt, app.width, app.height) {
            break 'cycle1;
        }
        notice(wide_ptr!(
            "Use even dimensions from 64 to 4,096 pixels and at most 9,437,184 pixels per frame."
        ));
        ui.initial_page = if (is(
            opt,
            c"size".as_ptr().cast_mut(),
            c"custom".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            wide_ptr!("Custom size")
        } else {
            wide_ptr!("Video")
        };
    }
    if !app.prefs.is_null() {
        let saved: *mut Json = put(app.prefs, c"video".as_ptr().cast_mut(), node(OBJECT));
        setstr(
            saved,
            c"size".as_ptr().cast_mut(),
            text(opt, c"size".as_ptr().cast_mut()),
        );
        setstr(
            saved,
            c"quality".as_ptr().cast_mut(),
            text(opt, c"quality".as_ptr().cast_mut()),
        );
        setstr(
            saved,
            c"format".as_ptr().cast_mut(),
            text(opt, c"format".as_ptr().cast_mut()),
        );
        setnum(
            saved,
            c"fps".as_ptr().cast_mut(),
            num(opt, c"fps".as_ptr().cast_mut()),
        );
        setnum(saved, c"width".as_ptr().cast_mut(), width);
        setnum(saved, c"height".as_ptr().cast_mut(), height);
        preferences_save();
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn video_title(title: *mut i8, capacity: i32, orbit: bool) {
    let base: *mut u16 = wcsrchr(&raw mut app.path as *mut u16, 92u16);
    let mut name: [u16; 300] = [0; 300];
    swprintf(
        &raw mut name as *mut u16,
        (((size_of::<[u16; 300]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%.240ls"),
        if !base.is_null() {
            base.offset(1isize)
        } else {
            (&raw mut app.path as *mut u16)
        },
    );
    let ext: *mut u16 = wcsrchr(&raw mut name as *mut u16, 46u16);
    if !ext.is_null() {
        (*ext) = 0u16;
    }
    if (*(&raw mut name as *mut u16)) == 0 {
        wcscpy(&raw mut name as *mut u16, wide_ptr!("House"));
    }
    wcscat(
        &raw mut name as *mut u16,
        if (orbit as i32) != 0 {
            wide_ptr!(" orbit")
        } else {
            wide_ptr!(" walkthrough")
        },
    );
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        &raw mut name as *mut u16,
        -1i32,
        title,
        capacity,
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        (*title.offset(0isize)) = 0 as i8;
    }
}

#[no_mangle]
pub unsafe extern "C" fn record_command(cmd: i32) -> bool {
    if cmd == WALK_RECORD {
        if recording_active() {
            return true;
        }
        let opts: *mut Json = node(OBJECT);
        let path: *mut u16 = file_buffer();
        let mut name: [i8; 1024] = [0; 1024];
        video_title(
            &raw mut name as *mut i8,
            ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
            false,
        );
        if (video_options(opts, cmd) as i32) != 0
            && (video_path(path, opts, &raw mut name as *mut i8) as i32) != 0
        {
            if app.view == PLAN_VIEW {
                show_view(ORBIT_VIEW);
            }
            if !record_quality(
                path,
                num(opts, c"width".as_ptr().cast_mut()) as i32,
                num(opts, c"height".as_ptr().cast_mut()) as i32,
                num(opts, c"fps".as_ptr().cast_mut()) as i32,
                GetTickCount64(),
                text(opts, c"quality".as_ptr().cast_mut()),
            ) {
                notice(wide_ptr!("Could not start recording. Check the file location and the selected Windows video encoder."));
            }
            update_ui();
            redraw();
        }
        free(path as *mut c_void);
        drop(opts);
        return true;
    }
    if !recording_active() {
        return true;
    }
    if cmd == WALK_PAUSE {
        recording_pause(GetTickCount64());
    }
    if cmd == WALK_FRAME && (recording.paused as i32) != 0 {
        recording.manual = true;
        if !app.gl.is_null() {
            RedrawWindow(
                app.gl,
                null_mut::<tagRECT>(),
                null_mut::<c_void>(),
                (1 | 256) as u32,
            );
        }
    }
    if cmd == WALK_STOP_RECORD {
        recording_finish();
    }
    update_ui();
    redraw();
    return true;
}
