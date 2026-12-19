use crate::gl::{self, fixed::*};
use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::ptr::NonNull;
use std::rc::Rc;

const CLIP_BYTES: u64 = 512 * 1024 * 1024;
const FRAME_LIMIT: i32 = 18_000;

#[derive(Clone, Copy)]
struct VideoFormat {
    width: i32,
    height: i32,
    fps: i32,
    bitrate: u32,
}

fn bitrate(width: i32, height: i32, fps: i32, quality: &CStr) -> u32 {
    let bpp = match quality.to_bytes() {
        b"low" => 0.04,
        b"medium" => 0.07,
        b"max" => 0.18,
        _ => 0.11,
    };
    let rate = f64::from(width) * f64::from(height) * f64::from(fps) * bpp;
    clamp(rate, 1_000_000., 80_000_000.).round() as u32
}

#[no_mangle]
pub unsafe extern "C" fn video_bitrate(w: i32, h: i32, fps: i32, quality: *mut i8) -> u32 {
    // SAFETY: quality is optional terminated text, used only during this read.
    let quality = if quality.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(quality) }
    };
    bitrate(w, h, fps, quality)
}

enum Codec {
    Nv12,
    Vp9,
    H264,
}

impl VideoFormat {
    fn new(width: i32, height: i32, fps: i32, quality: &CStr) -> Option<Self> {
        if !(64..=4096).contains(&width)
            || !(64..=4096).contains(&height)
            || (width | height) & 1 != 0
            || width * height > 4096 * 2304
            || !(1..=60).contains(&fps)
        {
            return None;
        }
        Some(Self {
            width,
            height,
            fps,
            bitrate: bitrate(width, height, fps, quality),
        })
    }

    fn pixels(self) -> usize {
        self.width as usize * self.height as usize
    }

    fn time(self, frame: i32) -> i64 {
        i64::from(frame) * 10_000_000 / i64::from(self.fps)
    }

    fn media_type(self, codec: Codec) -> Option<Com<IMFMediaType>> {
        let mut raw = null_mut();
        // SAFETY: Media Foundation is active on this thread. A successful
        // creation transfers one reference, released on every error path.
        let media = unsafe {
            if MFCreateMediaType(&mut raw) < 0 {
                return None;
            }
            Com::from_raw(raw)?
        };
        let size = (self.width as u64) << 32 | self.height as u64;
        let rate = (self.fps as u64) << 32 | 1;
        let subtype = match codec {
            Codec::Nv12 => &raw const MFVideoFormat_NV12,
            Codec::Vp9 => &raw const MFVideoFormat_VP90,
            Codec::H264 => &raw const MFVideoFormat_H264,
        };
        // SAFETY: media owns this interface. The attribute keys and codec
        // identifiers are static Windows GUIDs. Ratios have nonzero denominators.
        let ok = unsafe {
            let api = &*(*raw).lpVtbl;
            (api.SetGUID)(
                raw,
                &raw const MF_MT_MAJOR_TYPE,
                &raw const MFMediaType_Video,
            ) >= 0
                && (api.SetGUID)(raw, &raw const MF_MT_SUBTYPE, subtype) >= 0
                && (api.SetUINT32)(
                    raw,
                    &raw const MF_MT_INTERLACE_MODE,
                    MFVideoInterlace_Progressive as u32,
                ) >= 0
                && (api.SetUINT64)(raw, &raw const MF_MT_FRAME_SIZE, size) >= 0
                && (api.SetUINT64)(raw, &raw const MF_MT_FRAME_RATE, rate) >= 0
                && (api.SetUINT64)(raw, &raw const MF_MT_PIXEL_ASPECT_RATIO, 1u64 << 32 | 1) >= 0
                && (matches!(codec, Codec::Nv12)
                    || (api.SetUINT32)(raw, &raw const MF_MT_AVG_BITRATE, self.bitrate) >= 0)
        };
        ok.then_some(media)
    }
}

pub(crate) struct VideoRuntime {
    _apartment: ComApartment,
}

impl VideoRuntime {
    pub(crate) fn start() -> Option<Self> {
        let apartment = ComApartment::multithreaded()?;
        // SAFETY: this thread has a usable COM apartment. Only a successful
        // startup acquires the matching shutdown obligation.
        if unsafe { MFStartup((2 << 16) | 112, 0) } < 0 {
            return None;
        }
        Some(Self {
            _apartment: apartment,
        })
    }
}

impl Drop for VideoRuntime {
    fn drop(&mut self) {
        // SAFETY: released on the creating thread before the apartment.
        unsafe {
            MFShutdown();
        }
    }
}

struct VideoTarget {
    final_path: DrawingPath,
    temp: DrawingPath,
    created: bool,
}

impl VideoTarget {
    fn new(path: &DrawingPath) -> Option<Self> {
        if path.is_empty() || path.units().len() > 32720 {
            return None;
        }
        let mut units = staged_path(path)?.units().to_vec();
        units.extend(
            if path.has_extension(".webm") {
                ".webm"
            } else {
                ".mp4"
            }
            .encode_utf16(),
        );
        Some(Self {
            final_path: path.clone(),
            temp: DrawingPath::new(&units)?,
            created: false,
        })
    }

    fn publish(mut self) -> bool {
        if !self.created {
            return false;
        }
        let mut data = _WIN32_FILE_ATTRIBUTE_DATA::default();
        // SAFETY: the stream has closed. Both names are owned and terminated.
        let moved = unsafe {
            GetFileAttributesExW(
                self.temp.as_ptr(),
                GetFileExInfoStandard,
                (&raw mut data).cast(),
            ) != 0
                && data.nFileSizeHigh == 0
                && (1..=CLIP_BYTES).contains(&u64::from(data.nFileSizeLow))
                && MoveFileExW(self.temp.as_ptr(), self.final_path.as_ptr(), 1 | 8) != 0
        };
        if moved {
            self.created = false;
        }
        moved
    }
}

impl Drop for VideoTarget {
    fn drop(&mut self) {
        if self.created {
            // SAFETY: only delete a temporary file we created exclusively.
            unsafe {
                DeleteFileW(self.temp.as_ptr());
            }
        }
    }
}

struct VideoStream {
    object: Com<IMFByteStream>,
    open: bool,
}

impl VideoStream {
    fn create(target: &mut VideoTarget) -> Option<Self> {
        let mut raw = null_mut();
        // SAFETY: the temporary name remains live. Never take ownership of
        // an existing file or attempt to remove it after a failed open.
        unsafe {
            if MFCreateFile(
                MF_ACCESSMODE_READWRITE,
                MF_OPENMODE_FAIL_IF_EXIST,
                MF_FILEFLAGS_NONE,
                target.temp.as_ptr(),
                &mut raw,
            ) < 0
            {
                return None;
            }
            target.created = true;
            Some(Self {
                object: Com::from_raw(raw)?,
                open: true,
            })
        }
    }

    fn length(&self) -> Result<u64, i32> {
        let stream = self.object.ptr();
        let mut bytes = 0;
        // SAFETY: the stream owns its COM reference until after this call.
        let status = unsafe { ((*(*stream).lpVtbl).GetLength)(stream, &mut bytes) };
        if status >= 0 {
            Ok(bytes)
        } else {
            Err(status)
        }
    }

    fn finish(&mut self, via_sink_writer: bool) -> bool {
        const MF_E_INVALIDREQUEST: i32 = 0xc00d36b2u32 as i32;
        const MF_E_SHUTDOWN: i32 = 0xc00d3e85u32 as i32;
        // Finalizing and releasing the MP4 sink can already shut down the
        // byte stream. WebM writes to it directly and still requires Close.
        if via_sink_writer && matches!(self.length(), Err(MF_E_INVALIDREQUEST | MF_E_SHUTDOWN)) {
            self.open = false;
            return true;
        }
        self.close()
    }

    fn close(&mut self) -> bool {
        if !std::mem::take(&mut self.open) {
            return true;
        }
        let stream = self.object.ptr();
        // SAFETY: close once, then release the owned interface reference.
        unsafe { ((*(*stream).lpVtbl).Close)(stream) >= 0 }
    }
}

impl Drop for VideoStream {
    fn drop(&mut self) {
        self.close();
    }
}

enum VideoSink {
    WebM(Option<NonNull<WebM>>),
    H264 {
        writer: Com<IMFSinkWriter>,
        track: u32,
    },
}

impl VideoSink {
    /// # Safety
    /// Keep the byte stream and its Media Foundation session live until the
    /// sink has finished or been dropped. WebM borrows the stream directly.
    unsafe fn create(
        target: &VideoTarget,
        file: &VideoStream,
        format: VideoFormat,
    ) -> Option<Self> {
        let webm = target.final_path.has_extension(".webm");
        let output = format.media_type(if webm { Codec::Vp9 } else { Codec::H264 })?;
        let input = format.media_type(Codec::Nv12)?;
        let stream = file.object.ptr();
        if webm {
            // SAFETY: all interfaces stay live through initialization.
            let handle = unsafe {
                webm_begin(
                    stream,
                    input.ptr(),
                    output.ptr(),
                    format.width,
                    format.height,
                    format.fps,
                )
            };
            return Some(Self::WebM(Some(NonNull::new(handle)?)));
        }
        let mut raw = null_mut();
        let mut track = 0;
        // SAFETY: the maker transfers its reference to writer. The two media
        // types and the output path stay live through BeginWriting.
        unsafe {
            if MFCreateSinkWriterFromURL(target.temp.as_ptr(), stream, null_mut(), &mut raw) < 0 {
                return None;
            }
            let writer = Com::from_raw(raw)?;
            let api = &*(*raw).lpVtbl;
            if (api.AddStream)(raw, output.ptr(), &mut track) < 0
                || (api.SetInputMediaType)(raw, track, input.ptr(), null_mut()) < 0
                || (api.BeginWriting)(raw) < 0
            {
                return None;
            }
            Some(Self::H264 { writer, track })
        }
    }

    fn submit(&mut self, sample: &Com<IMFSample>) -> bool {
        // SAFETY: the active sink and sample are owned by this call's thread.
        unsafe {
            match self {
                Self::WebM(Some(handle)) => webm_push(handle.as_ptr(), sample.ptr()),
                Self::WebM(None) => false,
                Self::H264 { writer, track } => {
                    let raw = writer.ptr();
                    ((*(*raw).lpVtbl).WriteSample)(raw, *track, sample.ptr()) >= 0
                }
            }
        }
    }

    fn finalize(mut self) -> bool {
        // SAFETY: a completed sink is consumed. Taking the WebM handle
        // before calling out also prevents cancellation from running twice.
        unsafe {
            match &mut self {
                Self::WebM(handle) => handle.take().is_some_and(|m| webm_end(m.as_ptr(), true)),
                Self::H264 { writer, .. } => {
                    let raw = writer.ptr();
                    ((*(*raw).lpVtbl).Finalize)(raw) >= 0
                }
            }
        }
    }
}

impl Drop for VideoSink {
    fn drop(&mut self) {
        if let Self::WebM(Some(handle)) = self {
            // SAFETY: not finalized. The stream still exists on this thread.
            unsafe {
                webm_end(handle.as_ptr(), false);
            }
        }
    }
}

/// The memory returned by Lock is uninitialized. Never publish a length
/// unless the complete NV12 frame was written and the lock was released.
struct FrameLock<'a> {
    buffer: &'a mut Com<IMFMediaBuffer>,
    bytes: &'a mut [MaybeUninit<u8>],
    locked: bool,
}

impl<'a> FrameLock<'a> {
    fn new(buffer: &'a mut Com<IMFMediaBuffer>, size: u32) -> Option<Self> {
        let raw = buffer.ptr();
        let mut dst = null_mut();
        let mut capacity = 0;
        // SAFETY: the private buffer is not yet attached to a sample. The
        // COM contract grants access to capacity bytes up to Unlock.
        unsafe {
            if ((*(*raw).lpVtbl).Lock)(raw, &mut dst, &mut capacity, null_mut()) < 0 {
                return None;
            }
            if dst.is_null() || capacity < size {
                ((*(*raw).lpVtbl).Unlock)(raw);
                return None;
            }
            let bytes = std::slice::from_raw_parts_mut(dst.cast(), size as usize);
            Some(Self {
                buffer,
                bytes,
                locked: true,
            })
        }
    }

    fn unlock(&mut self) -> bool {
        if !self.locked {
            return true;
        }
        self.locked = false;
        self.bytes = &mut [];
        let raw = self.buffer.ptr();
        // SAFETY: this owner acquired the outstanding lock on raw.
        unsafe { ((*(*raw).lpVtbl).Unlock)(raw) >= 0 }
    }

    fn convert(mut self, pixels: &[u32], format: VideoFormat) -> bool {
        let size = self.bytes.len() as u32;
        if !nv12(
            self.bytes,
            pixels,
            format.width as usize,
            format.height as usize,
        ) || !self.unlock()
        {
            return false;
        }
        let raw = self.buffer.ptr();
        // SAFETY: nv12 initialized every byte and no mapped slice remains.
        unsafe { ((*(*raw).lpVtbl).SetCurrentLength)(raw, size) >= 0 }
    }
}

impl Drop for FrameLock<'_> {
    fn drop(&mut self) {
        self.unlock();
    }
}

/// Field order also governs cancellation. Drop the sink before the stream,
/// close both before shutdown, and only then remove an unpublished file.
pub(crate) struct Encoder {
    sink: VideoSink,
    stream: VideoStream,
    runtime: VideoRuntime,
    target: VideoTarget,
    format: VideoFormat,
    frames: i32,
}

impl Encoder {
    pub(crate) fn open(
        path: &DrawingPath,
        width: i32,
        height: i32,
        fps: i32,
        quality: &CStr,
    ) -> Option<Self> {
        let format = VideoFormat::new(width, height, fps, quality)?;
        let mut target = VideoTarget::new(path)?;
        let runtime = VideoRuntime::start()?;
        let stream = VideoStream::create(&mut target)?;
        // SAFETY: both stream and runtime move into this owner. Their COM
        // addresses are stable, and neither can be dropped ahead of the sink.
        let sink = unsafe { VideoSink::create(&target, &stream, format)? };
        Some(Self {
            sink,
            stream,
            runtime,
            target,
            format,
            frames: 0,
        })
    }

    fn sample(&self, pixels: &[u32]) -> Option<Com<IMFSample>> {
        let size = (self.format.pixels() * 3 / 2) as u32;
        let mut raw = null_mut();
        // SAFETY: runtime remains active. Each factory supplies a distinct
        // reference, including on the paths that fail during setup.
        let mut buffer = unsafe {
            if MFCreateMemoryBuffer(size, &mut raw) < 0 {
                return None;
            }
            Com::from_raw(raw)?
        };
        if !FrameLock::new(&mut buffer, size)?.convert(pixels, self.format) {
            return None;
        }
        let start = self.format.time(self.frames);
        let duration = self.format.time(self.frames + 1) - start;
        let mut raw = null_mut();
        // SAFETY: AddBuffer retains a reference. The original owned buffer
        // and sample are released independently on failure.
        unsafe {
            if MFCreateSample(&mut raw) < 0 {
                return None;
            }
            let sample = Com::from_raw(raw)?;
            let api = &*(*raw).lpVtbl;
            if (api.AddBuffer)(raw, buffer.ptr()) < 0
                || (api.SetSampleTime)(raw, start) < 0
                || (api.SetSampleDuration)(raw, duration) < 0
            {
                return None;
            }
            Some(sample)
        }
    }

    pub(crate) fn write(&mut self, pixels: &[u32]) -> bool {
        if pixels.len() != self.format.pixels()
            || self.frames >= FRAME_LIMIT
            || !self.stream.length().is_ok_and(|n| n < CLIP_BYTES)
        {
            return false;
        }
        let Some(sample) = self.sample(pixels) else {
            return false;
        };
        if !self.sink.submit(&sample) {
            return false;
        }
        self.frames += 1;
        true
    }

    fn near_limit(&self) -> bool {
        self.stream
            .length()
            .is_ok_and(|n| n >= CLIP_BYTES - 24 * 1024 * 1024)
    }

    pub(crate) fn finish(mut self, save: bool) -> bool {
        if !save || self.frames == 0 {
            return false;
        }
        let via_sink_writer = matches!(self.sink, VideoSink::H264 { .. });
        let ok = self.sink.finalize();
        let closed = ok && self.stream.finish(via_sink_writer);
        std::mem::drop(self.stream);
        std::mem::drop(self.runtime);
        ok && closed && self.target.publish()
    }
}

/// Opaque C handle. Native callers may return only handles opened on this
/// thread. Their pointers are compared for identity and never dereferenced.
pub struct Movie(RefCell<Option<Encoder>>);

thread_local! {
    static MOVIES: RefCell<Vec<Rc<Movie>>> = const { RefCell::new(Vec::new()) };
}

fn native_movie(handle: *mut Movie) -> Option<Rc<Movie>> {
    MOVIES
        .try_with(|open| {
            open.try_borrow()
                .ok()?
                .iter()
                .find(|m| std::ptr::eq(Rc::as_ptr(m), handle))
                .cloned()
        })
        .ok()
        .flatten()
}

/// # Safety
/// The path and optional quality are readable, terminated strings. Return
/// this handle to movie_end on this thread before shutting down the host.
#[no_mangle]
pub unsafe extern "C" fn movie_begin(
    path: *mut u16,
    width: i32,
    height: i32,
    fps: i32,
    quality: *mut i8,
) -> *mut Movie {
    // SAFETY: the path and bitrate choice are copied before any COM call.
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return null_mut();
    };
    let quality = if quality.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(quality) }
    };
    let quality = quality.to_owned();
    let Some(encoder) = Encoder::open(&path, width, height, fps, &quality) else {
        return null_mut();
    };
    let movie = Rc::new(Movie(RefCell::new(Some(encoder))));
    let handle = Rc::as_ptr(&movie).cast_mut();
    if MOVIES
        .try_with(|open| open.borrow_mut().push(movie))
        .is_err()
    {
        return null_mut();
    }
    handle
}

/// # Safety
/// For a live handle, pixels must contain one readable, tightly packed
/// frame. Nested submissions and calls on another thread are rejected.
#[no_mangle]
pub unsafe extern "C" fn movie_frame(handle: *mut Movie, pixels: *mut u32) -> bool {
    if pixels.is_null() || !pixels.is_aligned() {
        return false;
    }
    let Some(movie) = native_movie(handle) else {
        return false;
    };
    let Ok(mut slot) = movie.0.try_borrow_mut() else {
        return false;
    };
    let Some(encoder) = slot.as_mut() else {
        return false;
    };
    // SAFETY: the native caller guarantees one complete frame. Its area was
    // checked during creation, and a nested close cannot free the encoder.
    encoder.write(unsafe { std::slice::from_raw_parts(pixels, encoder.format.pixels()) })
}

/// # Safety
/// Consume only a handle obtained from movie_begin, on its opening thread.
#[no_mangle]
pub unsafe extern "C" fn movie_end(handle: *mut Movie, save: bool) -> bool {
    let Some(movie) = native_movie(handle) else {
        return false;
    };
    let Some(encoder) = movie
        .0
        .try_borrow_mut()
        .ok()
        .and_then(|mut slot| slot.take())
    else {
        return false;
    };
    // Detach before finalization, which can run COM callbacks.
    MOVIES.with_borrow_mut(|open| open.retain(|m| !Rc::ptr_eq(m, &movie)));
    encoder.finish(save)
}

// Limited-range BT.601 with one averaged UV pair per 2x2 block. Encoder
// buffers are uninitialized until every luma and chroma byte is written.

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
    path: &DrawingPath,
    width: i32,
    height: i32,
    fps: i32,
    now: u64,
    quality: &CStr,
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
    if !on_editor_thread() {
        return false;
    }
    // SAFETY: copy the supplied filename before entering the encoder.
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    unsafe { record_quality(&path, width, height, fps, now, c"high") }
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

/// # Safety
/// Open the native file dialog on the initialized desktop thread.
pub(crate) unsafe fn choose_video(webm: bool, title: &CStr) -> Option<DrawingPath> {
    let (ext, filter) = if webm {
        ("webm", "VP9 video (*.webm)\0*.webm\0")
    } else {
        ("mp4", "H.264 video (*.mp4)\0*.mp4\0")
    };
    let suffix: Vec<_> = format!(".{ext}").encode_utf16().collect();
    let name = media_name(title, &suffix)?;
    unsafe { choose_file(name.units(), true, ext, filter) }
}

/// # Safety
/// The output holds a complete native path. Read the options and title on
/// the editor thread before showing a dialog which can reenter the editor.
#[no_mangle]
pub unsafe extern "C" fn video_path(path: *mut u16, opt: *mut Json, title: *mut i8) -> bool {
    if path.is_null() || !editor_available() {
        return false;
    }
    let webm = unsafe { PlanRef::from_raw(opt) }.is(c"format", c"webm");
    let title = if title.is_null() {
        CString::default()
    } else {
        unsafe { CStr::from_ptr(title) }.to_owned()
    };
    let Some(result) = (unsafe { choose_video(webm, &title) }) else {
        return false;
    };
    unsafe { put_wide(path, DRAWING_PATH_UNITS, result.units()) }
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

pub(crate) fn clip_title(path: &DrawingPath, orbit: bool) -> CString {
    let file = path_leaf(path.units());
    let short = &file[..file.len().min(240)];
    let stem = &short[..short
        .iter()
        .rposition(|&ch| ch == 46)
        .unwrap_or(short.len())];
    let mut title = if stem.is_empty() {
        "House".to_owned()
    } else {
        String::from_utf16_lossy(stem)
    };
    title.push_str(if orbit { " orbit" } else { " walkthrough" });
    CString::new(title).unwrap_or_default()
}

/// # Safety
/// Supply capacity writable bytes. A short output is empty, never partial.
#[no_mangle]
pub unsafe extern "C" fn video_title(title: *mut i8, capacity: i32, orbit: bool) {
    if title.is_null() || capacity <= 0 {
        return;
    }
    let name = if editor_available() {
        clip_title(&DrawingPath::current(&app()), orbit)
    } else {
        CString::default()
    };
    let bytes = name.as_bytes_with_nul();
    // SAFETY: copy only initialized bytes into the stated capacity.
    unsafe {
        if bytes.len() <= capacity as usize {
            std::ptr::copy_nonoverlapping(bytes.as_ptr().cast(), title, bytes.len());
        } else {
            title.write(0);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn record_command(cmd: i32) -> bool {
    if cmd == WALK_RECORD {
        if recording_active() {
            return true;
        }
        let mut opts = json::Owned::empty_object();
        let name = clip_title(&DrawingPath::current(&app()), false);
        if !video_options(opts.as_mut_ptr(), cmd) {
            return true;
        }
        if let Some(path) = choose_video(opts.view().is(c"format", c"webm"), &name) {
            if app().view.get() == PLAN_VIEW {
                show_view(ORBIT_VIEW);
            }
            let format = opts.view();
            if !record_quality(
                &path,
                format.num(c"width") as i32,
                format.num(c"height") as i32,
                format.num(c"fps") as i32,
                GetTickCount64(),
                format.text(c"quality"),
            ) {
                notice(wide_ptr!("Could not start recording. Check the file location and the selected Windows video encoder."));
            }
            update_ui();
            redraw();
        }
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
fn movie_limits_apply_before_starting_the_encoder() {
    for (w, h, fps) in [
        (63, 64, 30),
        (64, 65, 30),
        (4096, 4096, 24),
        (64, 64, 0),
        (64, 64, 61),
        (i32::MAX, i32::MAX, i32::MAX),
    ] {
        assert!(VideoFormat::new(w, h, fps, c"max").is_none());
    }
    let f = VideoFormat::new(4096, 2304, 60, c"max").unwrap();
    assert_eq!(f.bitrate, 80_000_000);
    assert_eq!(f.time(60), 10_000_000);
    assert_eq!(f.pixels(), 4096 * 2304);
    let f = VideoFormat::new(128, 96, 24, c"low").unwrap();
    assert_eq!(f.bitrate, 1_000_000);
    assert_eq!(f.time(24), 10_000_000);
    assert_eq!(f.time(1), 416666);
    assert_eq!(bitrate(1920, 1080, 30, c"medium"), 4_354_560);
}

#[test]
fn video_titles_and_temporary_paths_retain_the_selected_extension() {
    let path = |s: &str| DrawingPath::new(&s.encode_utf16().collect::<Vec<_>>()).unwrap();
    assert_eq!(&*clip_title(&path(""), false), c"House walkthrough");
    let file = path(r"C:\\renovation\\Front.1.house");
    assert_eq!(&*clip_title(&file, true), c"Front.1 orbit");
    assert!(VideoTarget::new(&path("")).is_none());
    let first = VideoTarget::new(&path("Front.WeBM")).unwrap();
    assert!(first.temp.has_extension(".tmp.webm"));
    assert!(first.final_path.has_extension(".webm"));
    assert!(VideoTarget::new(&path("Front.mp4"))
        .unwrap()
        .temp
        .has_extension(".tmp.mp4"));
    assert!(VideoTarget::new(&path(&"A".repeat(32721))).is_none());
}

#[test]
fn native_movie_lookup_rejects_busy_and_retired_handles() {
    let owner = Rc::new(Movie(RefCell::new(None)));
    let key = Rc::as_ptr(&owner).cast_mut();
    assert!(native_movie(key).is_none());
    MOVIES.with_borrow_mut(|v| v.push(owner.clone()));
    let guard = owner.0.borrow_mut();
    assert!(native_movie(key).is_some());
    // SAFETY: the handle is registered and remains borrowed by the outer
    // operation. Neither call can consume or edit its contents.
    unsafe {
        assert!(!movie_frame(key, null_mut()));
        assert!(!movie_end(key, true));
    }
    std::mem::drop(guard);
    assert!(native_movie(key).is_some());
    MOVIES.with_borrow_mut(|v| v.clear());
    assert!(native_movie(key).is_none());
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
