use crate::gl::{self, fixed::*};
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
unsafe fn media_format(type_: *mut IMFMediaType, m: *mut Movie, codec: *const _GUID) -> bool {
    return (((*(*type_).lpVtbl).SetGUID)(
        type_,
        &raw const MF_MT_MAJOR_TYPE,
        &raw const MFMediaType_Video,
    ) >= 0
        && ((*(*type_).lpVtbl).SetGUID)(type_, &raw const MF_MT_SUBTYPE, codec) >= 0
        && ((*(*type_).lpVtbl).SetUINT32)(
            type_,
            &raw const MF_MT_INTERLACE_MODE,
            MFVideoInterlace_Progressive as u32,
        ) >= 0
        && ((*(*type_).lpVtbl).SetUINT64)(
            type_,
            &raw const MF_MT_FRAME_SIZE,
            ((((*m).width as u64) << 32) | (((*m).height as u32) as u64)),
        ) >= 0
        && ((*(*type_).lpVtbl).SetUINT64)(
            type_,
            &raw const MF_MT_FRAME_RATE,
            ((((*m).fps as u64) << 32) | 1u64),
        ) >= 0
        && ((*(*type_).lpVtbl).SetUINT64)(
            type_,
            &raw const MF_MT_PIXEL_ASPECT_RATIO,
            4294967297u64,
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
                (&raw const MFVideoFormat_VP90)
            } else {
                (&raw const MFVideoFormat_H264)
            },
        ) as i32)
            != 0
        && ((*(*out).lpVtbl).SetUINT32)(
            out,
            &raw const MF_MT_AVG_BITRATE,
            video_bitrate(width, height, fps, quality),
        ) >= 0
        && MFCreateMediaType(&raw mut in_) >= 0
        && (media_format(in_, m, &raw const MFVideoFormat_NV12) as i32) != 0);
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
            && ((*(*(*m).writer).lpVtbl).AddStream)((*m).writer, out, &raw mut (*m).track) >= 0
            && ((*(*(*m).writer).lpVtbl).SetInputMediaType)(
                (*m).writer,
                (*m).track,
                in_,
                null_mut::<IMFAttributes>(),
            ) >= 0
            && ((*(*(*m).writer).lpVtbl).BeginWriting)((*m).writer) >= 0);
    }
    if !in_.is_null() {
        ((*(*in_).lpVtbl).Release)(in_);
    }
    if !out.is_null() {
        ((*(*out).lpVtbl).Release)(out);
    }
    if !ok {
        movie_end(m, false);
        return null_mut::<Movie>();
    }
    return m;
}

// Limited-range BT.601 with one averaged UV pair per 2x2 block. Encoder
// buffers are uninitialized until every luma and chroma byte is written.
use std::mem::MaybeUninit;

fn nv12(dst: &mut [MaybeUninit<u8>], src: &[u32], width: usize, height: usize) -> bool {
    if width == 0
        || height == 0
        || (width | height) & 1 != 0
        || width.checked_mul(height) != Some(src.len())
        || src.len().checked_add(src.len() / 2) != Some(dst.len())
    {
        return false;
    }
    let (luma, chroma) = dst.split_at_mut(src.len());
    let mut pairs = chroma.chunks_exact_mut(2);
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            let (mut rr, mut gg, mut bb) = (0, 0, 0);
            for i in [y * width + x, (y + 1) * width + x] {
                for j in [i, i + 1] {
                    let [b, g, r, _] = src[j].to_le_bytes().map(i32::from);
                    luma[j].write((16 + ((66 * r + 129 * g + 25 * b + 128) >> 8)) as u8);
                    rr += r;
                    gg += g;
                    bb += b;
                }
            }
            let Some(pair) = pairs.next() else {
                return false;
            };
            pair[0].write((128 + ((-38 * rr - 74 * gg + 112 * bb + 512) >> 10)) as u8);
            pair[1].write((128 + ((112 * rr - 94 * gg - 18 * bb + 512) >> 10)) as u8);
        }
    }
    true
}

/// # Safety
/// m belongs to the current thread and was returned by movie_begin. Supply
/// one readable, tightly packed frame for its dimensions. The caller may
/// not reenter this encoder until the operation finishes.
#[no_mangle]
pub unsafe extern "C" fn movie_frame(m: *mut Movie, pixels: *mut u32) -> bool {
    if m.is_null() || pixels.is_null() || !pixels.is_aligned() {
        return false;
    }
    let Some(count) = gl::pixel_count((*m).width, (*m).height) else {
        return false;
    };
    // SAFETY: the native caller guarantees the complete frame is readable.
    unsafe { submit_frame(m, std::slice::from_raw_parts(pixels, count)) }
}

unsafe fn submit_frame(m: *mut Movie, pixels: &[u32]) -> bool {
    let (width, height) = ((*m).width, (*m).height);
    if gl::pixel_count(width, height) != Some(pixels.len()) || pixels.len() > 4096 * 2304 {
        return false;
    }

    let mut buffer: *mut IMFMediaBuffer = null_mut::<IMFMediaBuffer>();
    let mut sample: *mut IMFSample = null_mut::<IMFSample>();
    let mut dst: *mut u8 = null_mut::<u8>();
    let mut capacity = 0u32;
    let size: u32 = (((*m).width * (*m).height * 3) / 2) as u32;
    let start: i64 = (((*m).frame as i64) * 10000000i64) / ((*m).fps as i64);
    let end: i64 = ((((*m).frame + 1) as i64) * 10000000i64) / ((*m).fps as i64);
    let mut bytes: u64 = 0u64;
    let mut ok: bool = (*m).frame < 18000
        && ((*(*(*m).stream).lpVtbl).GetLength)((*m).stream, &raw mut bytes) >= 0
        && bytes < 512u64 * 1024u64 * 1024u64
        && MFCreateMemoryBuffer(size, &raw mut buffer) >= 0
        && ((*(*buffer).lpVtbl).Lock)(buffer, &raw mut dst, &mut capacity, null_mut::<u32>()) >= 0;
    if ok {
        // SAFETY: a successful Lock exposes capacity bytes until Unlock.
        // Treat them as uninitialized until conversion has filled both planes.
        let converted = !dst.is_null()
            && capacity >= size
            && nv12(
                unsafe { std::slice::from_raw_parts_mut(dst.cast(), size as usize) },
                pixels,
                width as usize,
                height as usize,
            );
        ok = (((*(*buffer).lpVtbl).Unlock)(buffer) >= 0
            && converted
            && ((*(*buffer).lpVtbl).SetCurrentLength)(buffer, size) >= 0
            && MFCreateSample(&raw mut sample) >= 0
            && ((*(*sample).lpVtbl).AddBuffer)(sample, buffer) >= 0
            && ((*(*sample).lpVtbl).SetSampleTime)(sample, start) >= 0
            && ((*(*sample).lpVtbl).SetSampleDuration)(sample, end - start) >= 0
            && (if !(*m).webm.is_null() {
                (webm_push((*m).webm, sample) as i32)
            } else {
                ((((*(*(*m).writer).lpVtbl).WriteSample)((*m).writer, (*m).track, sample) >= 0)
                    as i32)
            }) != 0);
    }
    if !sample.is_null() {
        ((*(*sample).lpVtbl).Release)(sample);
    }
    if !buffer.is_null() {
        ((*(*buffer).lpVtbl).Release)(buffer);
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
            && ((*(*(*m).writer).lpVtbl).Finalize)((*m).writer) >= 0) as i32)
    }) != 0);
    if !(*m).writer.is_null() {
        ((*(*(*m).writer).lpVtbl).Release)((*m).writer);
    }
    if !(*m).stream.is_null() {
        ((*(*(*m).stream).lpVtbl).Close)((*m).stream);
        ((*(*(*m).stream).lpVtbl).Release)((*m).stream);
    }
    if (*m).startup {
        MFShutdown();
    }
    if (*m).com {
        CoUninitialize();
    }
    if (*m).created {
        let mut data: _WIN32_FILE_ATTRIBUTE_DATA = _WIN32_FILE_ATTRIBUTE_DATA::default();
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

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

/// One encoder, always finalized or canceled on its creating thread. The
/// temporary output is not moved into place on an early return.
pub(crate) struct Encoder(Option<NonNull<Movie>>);

impl Encoder {
    /// # Safety
    /// The path and quality are terminated strings readable during this call.
    pub(crate) unsafe fn open(
        path: *mut u16,
        width: i32,
        height: i32,
        fps: i32,
        quality: *mut i8,
    ) -> Option<Self> {
        // SAFETY: the caller supplies the strings. movie_begin validates
        // dimensions and either returns a new encoder or frees its partial state.
        let movie = unsafe { movie_begin(path, width, height, fps, quality) };
        Some(Self(Some(NonNull::new(movie)?)))
    }

    pub(crate) fn write(&mut self, pixels: &[u32]) -> bool {
        let Some(movie) = self.0 else { return false };
        // SAFETY: private unique owner, and submit_frame checks the length.
        unsafe { submit_frame(movie.as_ptr(), pixels) }
    }

    fn near_limit(&self) -> bool {
        let Some(movie) = self.0 else { return true };
        let mut bytes = 0;
        // SAFETY: the encoder keeps the output stream alive.
        unsafe {
            let stream = movie.as_ref().stream;
            ((*(*stream).lpVtbl).GetLength)(stream, &mut bytes) >= 0
                && bytes >= (512 - 24) * 1024 * 1024
        }
    }

    pub(crate) fn finish(mut self, save: bool) -> bool {
        let Some(movie) = self.0.take() else {
            return false;
        };
        // SAFETY: take relinquishes our only handle exactly once.
        unsafe { movie_end(movie.as_ptr(), save) }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if let Some(movie) = self.0.take() {
            // SAFETY: still owned, success was never requested.
            unsafe {
                movie_end(movie.as_ptr(), false);
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct RecordingTime {
    start: u64,
    paused_at: u64,
    frames: i32,
    manual_frames: i32,
    fps: i32,
    paused: bool,
    manual: bool,
    failed: bool,
    full: bool,
}

impl RecordingTime {
    fn toggle_pause(&mut self, now: u64) {
        if self.paused {
            self.start = self
                .start
                .saturating_add(now.saturating_sub(self.paused_at));
        } else {
            self.paused_at = now;
        }
        self.paused = !self.paused;
    }

    fn due(self, now: u64) -> i32 {
        if self.full || self.failed || self.fps <= 0 {
            return 0;
        }
        if self.paused {
            return i32::from(self.manual);
        }
        let elapsed = now.saturating_sub(self.start).min(300_000);
        let timed = (elapsed * self.fps as u64 / 1000) as i32 + 1;
        let target = (timed + self.manual_frames + i32::from(self.manual)).min(300 * self.fps);
        (target - self.frames).clamp(0, self.fps)
    }
}

struct LiveVideo {
    encoder: Encoder,
    frame: Vec<u32>,
    readback: Vec<u32>,
    width: i32,
    height: i32,
    clock: RecordingTime,
}

fn scale_recording(
    src: &[u32],
    sw: i32,
    sh: i32,
    gl_order: bool,
    dst: &mut [u32],
    dw: i32,
    dh: i32,
) -> bool {
    if gl::pixel_count(sw, sh) != Some(src.len()) || gl::pixel_count(dw, dh) != Some(dst.len()) {
        return false;
    }
    let scale = (f64::from(dw) / f64::from(sw)).min(f64::from(dh) / f64::from(sh));
    let w = ((f64::from(sw) * scale).round() as i32).clamp(1, dw) as usize;
    let h = ((f64::from(sh) * scale).round() as i32).clamp(1, dh) as usize;
    let (dw, dh, sw, sh) = (dw as usize, dh as usize, sw as usize, sh as usize);
    let left = (dw - w) / 2;
    let top = (dh - h) / 2;
    if w != dw || h != dh {
        dst.fill(0);
    }
    for (y, row) in dst.chunks_exact_mut(dw).skip(top).take(h).enumerate() {
        let sy = ((2 * y + 1) * sh) / (2 * h);
        let sy = if gl_order { sh - 1 - sy } else { sy };
        let input = &src[sy * sw..(sy + 1) * sw];
        for (x, pixel) in row[left..left + w].iter_mut().enumerate() {
            let color = input[((2 * x + 1) * sw) / (2 * w)];
            *pixel = if gl_order {
                swap_red_blue(color) & 0xffffff
            } else {
                color
            };
        }
    }
    true
}

impl LiveVideo {
    fn submit(
        &mut self,
        pixels: &[u32],
        width: i32,
        height: i32,
        gl_order: bool,
        now: u64,
    ) -> bool {
        let pending = self.clock.due(now);
        if pending == 0 {
            return !self.clock.failed;
        }
        if !scale_recording(
            pixels,
            width,
            height,
            gl_order,
            &mut self.frame,
            self.width,
            self.height,
        ) {
            return false;
        }
        if self.clock.manual {
            self.clock.manual = false;
            self.clock.manual_frames += 1;
        }
        for _ in 0..pending {
            if self.clock.full {
                break;
            }
            if !self.encoder.write(&self.frame) {
                self.clock.failed = true;
                return false;
            }
            self.clock.frames += 1;
            self.clock.full = self.clock.frames >= 300 * self.clock.fps
                || (self.clock.frames % self.clock.fps == 0 && self.encoder.near_limit());
        }
        true
    }
}

thread_local! {
    static RECORDING: RefCell<Option<LiveVideo>> = const { RefCell::new(None) };
    static ENCODING: Cell<Option<RecordingTime>> = const { Cell::new(None) };
    static OPENING: Cell<bool> = const { Cell::new(false) };
}

// The encoder can pump window messages. Transfer ownership out of the slot
// before entering it. Reentrant status queries get a copy of the clock. A
// second submission or a close cannot take the encoder while it's in use.
fn with_video(run: impl FnOnce(&mut LiveVideo) -> bool) -> bool {
    let Some(mut video) = RECORDING.take() else {
        return false;
    };
    let _busy = EditorGuard::enter();
    let result = scoped_value(&ENCODING, Some(video.clock), || run(&mut video));
    RECORDING.set(Some(video));
    result
}

fn recording_time() -> Option<RecordingTime> {
    ENCODING
        .get()
        .or_else(|| RECORDING.with_borrow(|slot| slot.as_ref().map(|video| video.clock)))
}

#[no_mangle]
pub extern "C" fn recording_active() -> bool {
    recording_time().is_some()
}

#[no_mangle]
pub extern "C" fn recording_paused() -> bool {
    recording_time().is_some_and(|clock| clock.paused)
}

#[no_mangle]
pub extern "C" fn recording_count() -> i32 {
    recording_time().map_or(0, |clock| clock.frames)
}

unsafe fn record_quality(
    path: *mut u16,
    width: i32,
    height: i32,
    fps: i32,
    now: u64,
    quality: *mut i8,
) -> bool {
    if !on_editor_thread() || recording_active() || OPENING.get() {
        return false;
    }
    let _busy = EditorGuard::enter();
    scoped_value(&OPENING, true, || {
        let Some(encoder) = Encoder::open(path, width, height, fps, quality) else {
            return false;
        };
        let Some(frame) = zero_buffer((width as usize) * (height as usize)) else {
            return false;
        };
        let window = app().main.get();
        if !window.is_null() && SetTimer(window, 4, (1000 / fps).max(10) as u32, None) == 0 {
            return false;
        }
        RECORDING.set(Some(LiveVideo {
            encoder,
            frame,
            readback: Vec::new(),
            width,
            height,
            clock: RecordingTime {
                start: now,
                fps,
                ..Default::default()
            },
        }));
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn recording_start(
    path: *mut u16,
    width: i32,
    height: i32,
    fps: i32,
    now: u64,
) -> bool {
    record_quality(path, width, height, fps, now, c"high".as_ptr().cast_mut())
}

#[no_mangle]
pub unsafe extern "C" fn recording_end(save: bool) -> bool {
    let Some(video) = RECORDING.take() else {
        return false;
    };
    let _busy = EditorGuard::enter();
    scoped_value(&OPENING, true, || {
        let window = app().main.get();
        if !window.is_null() {
            KillTimer(window, 4);
        }
        video.encoder.finish(save && !video.clock.failed)
    })
}

#[no_mangle]
pub extern "C" fn recording_pause(now: u64) {
    RECORDING.with_borrow_mut(|slot| {
        if let Some(video) = slot {
            video.clock.toggle_pause(now);
        }
    });
}

/// # Safety
/// data must point to width * height initialized image pixels. Hold them
/// immutable until this submission returns.
#[no_mangle]
pub unsafe extern "C" fn recording_frame(
    data: *mut u32,
    width: i32,
    height: i32,
    gl_order: bool,
    now: u64,
) -> bool {
    if data.is_null() || !data.is_aligned() || width > 16384 || height > 16384 {
        return false;
    }
    let Some(n) = gl::pixel_count(width, height) else {
        return false;
    };
    with_video(|video| {
        // SAFETY: the caller supplies the image for this synchronous submission.
        let pixels = unsafe { std::slice::from_raw_parts(data, n) };
        video.submit(pixels, width, height, gl_order, now)
    })
}

#[no_mangle]
pub extern "C" fn recording_draw() {
    let now = GetTickCount64();
    if !gl::is_current() || recording_time().is_none_or(|clock| clock.due(now) == 0) {
        return;
    }
    let (width, height) = (app().width.get(), app().height.get());
    let Some(n) = gl::pixel_count(width, height) else {
        return;
    };
    with_video(|video| {
        if n > 16_777_216 || width > 16384 || height > 16384 {
            video.clock.failed = true;
            return false;
        }
        let mut pixels = std::mem::take(&mut video.readback);
        if n > pixels.len() && pixels.try_reserve_exact(n - pixels.len()).is_err() {
            video.clock.failed = true;
            return false;
        }
        pixels.resize(n, 0);
        let ok = gl::read_color(0, 0, width, height, &mut pixels)
            && glGetError() == 0
            && video.submit(&pixels, width, height, true, now);
        video.readback = pixels;
        video.clock.failed |= !ok;
        ok
    });
}

#[no_mangle]
pub unsafe extern "C" fn recording_finish() {
    if !recording_active() {
        return;
    }
    if ENCODING.get().is_some() {
        return;
    }
    let full = recording_time().is_some_and(|clock| clock.full);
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
    let Some(clock) = recording_time() else {
        return;
    };
    if ENCODING.get().is_some() {
        return;
    }
    if clock.failed || clock.full {
        recording_finish();
        return;
    }
    if clock.due(now) > 0 {
        redraw();
    }
    if !app().status.get().is_null() {
        let mut text0 = [0u16; 96];
        let seconds = clock.frames / clock.fps;
        swprintf(
            &raw mut text0 as *mut u16,
            (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("  %ls   %02d:%02d    %d frames"),
            if clock.paused {
                wide_ptr!("Recording paused")
            } else {
                wide_ptr!("Recording")
            },
            seconds / 60,
            seconds % 60,
            clock.frames,
        );
        SetWindowTextW(app().status.get(), &raw mut text0 as *mut u16);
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

fn valid_custom(n: f64) -> bool {
    return (n >= 64.0f64 && n <= 4096.0f64 && n == floor(n) && ((n as i32) & 1) == 0);
}

unsafe fn video_defaults(opt: *mut Json, vp9: bool) {
    let saved: *mut Json = get(app().prefs.get(), c"video".as_ptr().cast_mut());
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
        let mut values = [Setting::default(); 12];
        values[0] = Setting { page: wide_ptr!("Video"), path: c"size".as_ptr().cast_mut(), label: wide_ptr!("Frame size"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"view=Same as 3D view|720p=HD 1280 x 720|1080p=Full HD 1920 x 1080|2160p=4K UHD 3840 x 2160|custom=Custom size".as_ptr().cast_mut(), ..Default::default() };
        values[1] = Setting {
            page: wide_ptr!("Video"),
            path: c"fps".as_ptr().cast_mut(),
            label: wide_ptr!("Frames per second"),
            type_: INTEGER,
            initial: 30.0f64,
            min: 1.0f64,
            max: 60.0f64,
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
        };
        values
    };
    let mut n: i32 = 5;
    if cmd == ORBIT_FILE {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Video"),
            path: c"duration".as_ptr().cast_mut(),
            label: wide_ptr!("Duration (seconds)"),
            type_: REAL_VALUE,
            initial: 10.0f64,
            min: 0.1f64,
            max: 300.0f64,
            ..Default::default()
        };
    }
    if cmd != WALK_RECORD {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Video"),
            path: c"exposure".as_ptr().cast_mut(),
            label: wide_ptr!("Exposure"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -10i32 as f64,
            max: 10.0f64,
            ..Default::default()
        };
    }
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Custom size"),
        path: c"_help".as_ptr().cast_mut(),
        label: wide_ptr!("Frame size"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Choose Custom size on the Video page".as_ptr().cast_mut(),
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Custom size"),
        path: c"width".as_ptr().cast_mut(),
        label: wide_ptr!("Width in pixels (even)"),
        type_: INTEGER,
        initial: 1920.0f64,
        min: 64.0f64,
        max: 4096.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Custom size"),
        path: c"height".as_ptr().cast_mut(),
        label: wide_ptr!("Height in pixels (even)"),
        type_: INTEGER,
        initial: 1080.0f64,
        min: 64.0f64,
        max: 4096.0f64,
        ..Default::default()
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
        ..Default::default()
    };
    let mut width: f64 = 0.0;
    let mut height: f64 = 0.0;
    'cycle1: loop {
        if !inspect_settings(&raw mut ui) {
            return false;
        }
        width = num(opt, c"width".as_ptr().cast_mut());
        height = num(opt, c"height".as_ptr().cast_mut());
        if video_dimensions(opt, app().width.get(), app().height.get()) {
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
    if !app().prefs.get().is_null() {
        let saved: *mut Json = put(
            app().prefs.get(),
            c"video".as_ptr().cast_mut(),
            node(OBJECT),
        );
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
    let base: *mut u16 = wcsrchr(app().path.as_ptr().cast::<u16>(), 92u16);
    let mut name: [u16; 300] = [0; 300];
    swprintf(
        &raw mut name as *mut u16,
        (((size_of::<[u16; 300]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%.240ls"),
        if !base.is_null() {
            base.offset(1isize)
        } else {
            (app().path.as_ptr().cast::<u16>())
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
            if app().view.get() == PLAN_VIEW {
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
    if cmd == WALK_FRAME && recording_paused() {
        RECORDING.with_borrow_mut(|slot| {
            if let Some(video) = slot {
                video.clock.manual = true;
            }
        });
        if !app().gl.get().is_null() {
            RedrawWindow(
                app().gl.get(),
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

#[test]
fn recording_resize_keeps_borders_orientation_and_channels() {
    let mut out = [1; 8];
    let input = [0x44ff0000, 0x3300ff00, 0x990000ff, 0xffffffff];
    assert!(scale_recording(&input, 2, 2, true, &mut out, 4, 2));
    assert_eq!(out, [0, 0xff0000, 0xffffff, 0, 0, 0x0000ff, 0x00ff00, 0]);
    assert!(scale_recording(&input, 2, 2, false, &mut out, 2, 4));
    assert_eq!(&out[2..6], &input);
    assert!(!scale_recording(&input[..3], 2, 2, true, &mut out, 2, 4));
    assert!(!scale_recording(&input, 2, 2, true, &mut out[..7], 2, 4));
}

#[test]
fn recording_time_limits_and_backwards_clocks() {
    let mut clock = RecordingTime {
        start: 100,
        fps: 10,
        ..Default::default()
    };
    assert_eq!(clock.due(0), 1);
    clock.frames = 1;
    assert_eq!(clock.due(0), 0);
    clock.toggle_pause(200);
    assert_eq!(clock.due(800), 0);
    clock.manual = true;
    assert_eq!(clock.due(800), 1);
    clock.manual = false;
    clock.toggle_pause(800);
    assert_eq!(clock.due(800), 1);
    assert_eq!(clock.due(u64::MAX), 10);
    clock.frames = 2999;
    assert_eq!(clock.due(u64::MAX), 1);
}

#[test]
fn nv12_uses_limited_range_and_two_by_two_averages() {
    let mut output = [MaybeUninit::new(0u8); 6];
    for (pixels, expected) in [
        ([0; 4], [16, 16, 16, 16, 128, 128]),
        ([0xffffff; 4], [235, 235, 235, 235, 128, 128]),
        (
            [0xff0000, 0x00ff00, 0x0000ff, 0xffffff],
            [82, 144, 41, 235, 128, 128],
        ),
    ] {
        assert!(nv12(&mut output, &pixels, 2, 2));
        // SAFETY: the array is initialized before conversion as well as after.
        assert_eq!(output.map(|v| unsafe { v.assume_init() }), expected);
    }
    assert!(!nv12(&mut output[..5], &[0; 4], 2, 2));
    assert!(!nv12(&mut output, &[0; 4], 1, 4));
    assert!(!nv12(&mut output, &[0; 3], 2, 2));
}
