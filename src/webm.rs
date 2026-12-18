//! VP9 video in a WebM file. Windows supplies the encoder and the byte stream.
//!
//! `Muxer` builds the container in safe Rust: headers have a fixed size limit,
//! the file stops at 512 MB and cues are limited by the frame count. The rest of
//! this file adapts Media Foundation objects, which need unsafe calls.

use crate::{
    __MIDL___MIDL_itf_mfobjects_0000_0009_0003, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    IID_IMFTransform, IMFActivate, IMFByteStream, IMFCollection, IMFMediaBuffer, IMFMediaType,
    IMFSample, IMFTransform, IUnknown, MFCreateAlignedMemoryBuffer, MFCreateSample,
    MFMediaType_Video, MFShutdown, MFStartup, MFTEnumEx, MFVideoFormat_VP90, _GUID,
    _MFT_OUTPUT_DATA_BUFFER, _MFT_OUTPUT_STREAM_INFO, COINIT_MULTITHREADED,
    MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT,
    MFT_MESSAGE_COMMAND_DRAIN, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_END_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES,
    MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
};
use std::ffi::c_void;
use std::mem::transmute;
use std::ptr::{null_mut, NonNull};
use std::slice;

const FILE_LIMIT: u32 = 512 * 1024 * 1024;
const SAMPLE_LIMIT: u32 = 64 * 1024 * 1024;
const FRAME_LIMIT: u32 = 18000;
const CLUSTER_MS: u32 = 30000;
const APP: &[u8] = b"Open Architect";
/// Numbered features, each with a length: profile 0, 8 bit color, 4:2:0 chroma.
const VP9_FEATURES: [u8; 9] = [1, 1, 0, 3, 1, 8, 4, 1, 0];

const RPC_E_CHANGED_MODE: i32 = 0x80010106u32 as i32;
const MF_E_NOTACCEPTING: i32 = 0xC00D36B5u32 as i32;
const MF_E_TRANSFORM_NEED_MORE_INPUT: i32 = 0xC00D6D72u32 as i32;
const MF_VERSION: u32 = 2 << 16 | 112;

/// Matroska element numbers, including their length marker bits.
mod id {
    pub const EBML: u32 = 0x1A45DFA3;
    pub const EBML_VERSION: u32 = 0x4286;
    pub const EBML_READ_VERSION: u32 = 0x42F7;
    pub const EBML_MAX_ID_LENGTH: u32 = 0x42F2;
    pub const EBML_MAX_SIZE_LENGTH: u32 = 0x42F3;
    pub const DOC_TYPE: u32 = 0x4282;
    pub const DOC_TYPE_VERSION: u32 = 0x4287;
    pub const DOC_TYPE_READ_VERSION: u32 = 0x4285;
    pub const SEGMENT: u32 = 0x18538067;
    pub const SEEK_HEAD: u32 = 0x114D9B74;
    pub const SEEK: u32 = 0x4DBB;
    pub const SEEK_ID: u32 = 0x53AB;
    pub const SEEK_POSITION: u32 = 0x53AC;
    pub const INFO: u32 = 0x1549A966;
    pub const TIMESTAMP_SCALE: u32 = 0x2AD7B1;
    pub const MUXING_APP: u32 = 0x4D80;
    pub const WRITING_APP: u32 = 0x5741;
    pub const DURATION: u32 = 0x4489;
    pub const TRACKS: u32 = 0x1654AE6B;
    pub const TRACK_ENTRY: u32 = 0xAE;
    pub const TRACK_NUMBER: u32 = 0xD7;
    pub const TRACK_UID: u32 = 0x73C5;
    pub const TRACK_TYPE: u32 = 0x83;
    pub const FLAG_LACING: u32 = 0x9C;
    pub const DEFAULT_DURATION: u32 = 0x23E383;
    pub const CODEC_ID: u32 = 0x86;
    pub const CODEC_PRIVATE: u32 = 0x63A2;
    pub const VIDEO: u32 = 0xE0;
    pub const PIXEL_WIDTH: u32 = 0xB0;
    pub const PIXEL_HEIGHT: u32 = 0xBA;
    pub const CLUSTER: u32 = 0x1F43B675;
    pub const TIMESTAMP: u32 = 0xE7;
    pub const SIMPLE_BLOCK: u32 = 0xA3;
    pub const CUES: u32 = 0x1C53BB6B;
    pub const CUE_POINT: u32 = 0xBB;
    pub const CUE_TIME: u32 = 0xB3;
    pub const CUE_TRACK_POSITIONS: u32 = 0xB7;
    pub const CUE_TRACK: u32 = 0xF7;
    pub const CUE_CLUSTER_POSITION: u32 = 0xF1;
}

/// Destination of the container. Sizes are filled in by seeking back.
trait Output {
    fn write(&mut self, bytes: &[u8]) -> bool;
    fn seek(&mut self, position: u32) -> bool;
    fn flush(&mut self) -> bool;
}

/// Elements that are still being assembled. Failure sticks until `emit`.
struct Header {
    bytes: [u8; 1024],
    n: usize,
    failed: bool,
}

impl Header {
    fn new() -> Self {
        Header {
            bytes: [0; 1024],
            n: 0,
            failed: false,
        }
    }

    fn append(&mut self, src: &[u8]) {
        if src.len() > self.bytes.len() - self.n {
            self.failed = true;
            return;
        }
        self.bytes[self.n..self.n + src.len()].copy_from_slice(src);
        self.n += src.len();
    }

    /// Append the lowest `n` bytes of `x` in big endian order.
    fn be(&mut self, x: u64, n: usize) {
        self.append(&x.to_be_bytes()[8 - n..]);
    }

    fn tag(&mut self, code: u32, size: u32) {
        self.be(code.into(), bytes_required(code));
        let size = u64::from(size);
        let mut n = 1;
        while size >= (1 << (7 * n)) - 1 {
            n += 1;
        }
        self.be(size | 1 << (7 * n), n);
    }

    fn field_bytes(&mut self, code: u32, bytes: &[u8]) {
        self.tag(code, bytes.len() as u32);
        self.append(bytes);
    }

    fn field_uint(&mut self, code: u32, x: u32) {
        let n = bytes_required(x);
        self.tag(code, n as u32);
        self.be(x.into(), n);
    }

    /// Open an element of unknown size. The result marks where its data starts.
    fn master(&mut self, code: u32) -> usize {
        self.be(code.into(), bytes_required(code));
        self.be(0, 8);
        self.n
    }

    fn close_master(&mut self, start: usize) {
        if self.failed || start < 8 || start > self.n {
            self.failed = true;
            return;
        }
        let size = wide_size((self.n - start) as u32);
        self.bytes[start - 8..start].copy_from_slice(&size);
    }

    /// Reserve a seek entry and return the place of its position.
    fn seek_entry(&mut self, code: u32) -> usize {
        let seek = self.master(id::SEEK);
        self.tag(id::SEEK_ID, 4);
        self.be(code.into(), 4);
        self.tag(id::SEEK_POSITION, 4);
        let position = self.n;
        self.be(0, 4);
        self.close_master(seek);
        position
    }
}

fn bytes_required(x: u32) -> usize {
    (4 - x.leading_zeros() as usize / 8).max(1)
}

/// An element size that always takes eight bytes, so that it can be patched.
fn wide_size(size: u32) -> [u8; 8] {
    (1 << 56 | u64::from(size)).to_be_bytes()
}

struct Cue {
    time: u32,
    position: u32,
}

/// Positions count from the start of the file. They are zero until known.
struct Muxer<O> {
    file: O,
    position: u32,
    segment: u32,
    cluster: u32,
    cluster_time: u32,
    duration: u32,
    cues_position: u32,
    cues: Vec<Cue>,
    fps: i32,
    inputs: u32,
    outputs: u32,
}

impl<O: Output> Muxer<O> {
    fn new(file: O, fps: i32) -> Self {
        Muxer {
            file,
            position: 0,
            segment: 0,
            cluster: 0,
            cluster_time: 0,
            duration: 0,
            cues_position: 0,
            cues: Vec::new(),
            fps,
            inputs: 0,
            outputs: 0,
        }
    }

    fn write(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() > (FILE_LIMIT - self.position) as usize || !self.file.write(bytes) {
            return false;
        }
        self.position += bytes.len() as u32;
        true
    }

    fn emit(&mut self, h: &Header) -> bool {
        !h.failed && self.write(&h.bytes[..h.n])
    }

    fn patch(&mut self, at: u32, bytes: &[u8]) -> bool {
        u64::from(at) + bytes.len() as u64 <= u64::from(self.position)
            && self.file.seek(at)
            && self.file.write(bytes)
            && self.file.seek(self.position)
    }

    /// Fill in the size of an open element that ends at the current position.
    fn patch_size(&mut self, start: u32) -> bool {
        self.patch(start - 8, &wide_size(self.position - start))
    }

    fn start(&mut self, w: u32, height: u32) -> bool {
        let mut h = Header::new();
        let ebml = h.master(id::EBML);
        h.field_uint(id::EBML_VERSION, 1);
        h.field_uint(id::EBML_READ_VERSION, 1);
        h.field_uint(id::EBML_MAX_ID_LENGTH, 4);
        h.field_uint(id::EBML_MAX_SIZE_LENGTH, 8);
        h.field_bytes(id::DOC_TYPE, b"webm");
        h.field_uint(id::DOC_TYPE_VERSION, 4);
        h.field_uint(id::DOC_TYPE_READ_VERSION, 2);
        h.close_master(ebml);
        let segment = h.master(id::SEGMENT);
        self.segment = segment as u32;
        let head = h.master(id::SEEK_HEAD);
        let info_pos = h.seek_entry(id::INFO);
        let track_pos = h.seek_entry(id::TRACKS);
        self.cues_position = h.seek_entry(id::CUES) as u32;
        h.close_master(head);
        let info_at = (h.n - segment) as u32;
        let info = h.master(id::INFO);
        h.field_uint(id::TIMESTAMP_SCALE, 1000000);
        h.field_bytes(id::MUXING_APP, APP);
        h.field_bytes(id::WRITING_APP, APP);
        h.tag(id::DURATION, 8);
        self.duration = h.n as u32;
        h.be(0, 8);
        h.close_master(info);
        let track_at = (h.n - segment) as u32;
        let tracks = h.master(id::TRACKS);
        let entry = h.master(id::TRACK_ENTRY);
        h.field_uint(id::TRACK_NUMBER, 1);
        h.field_uint(id::TRACK_UID, 1);
        h.field_uint(id::TRACK_TYPE, 1);
        h.field_uint(id::FLAG_LACING, 0);
        let frame_ns = (1e9 / f64::from(self.fps)).round() as u32;
        h.field_uint(id::DEFAULT_DURATION, frame_ns);
        h.field_bytes(id::CODEC_ID, b"V_VP9");
        h.field_bytes(id::CODEC_PRIVATE, &VP9_FEATURES);
        let video = h.master(id::VIDEO);
        h.field_uint(id::PIXEL_WIDTH, w);
        h.field_uint(id::PIXEL_HEIGHT, height);
        h.close_master(video);
        h.close_master(entry);
        h.close_master(tracks);
        self.emit(&h)
            && self.patch(info_pos as u32, &info_at.to_be_bytes())
            && self.patch(track_pos as u32, &track_at.to_be_bytes())
    }

    fn close_cluster(&mut self) -> bool {
        self.cluster == 0 || self.patch_size(self.cluster)
    }

    /// Time of the next frame, or the length of the clip after the last one.
    fn time_ms(&self) -> f64 {
        1000.0 * f64::from(self.outputs) / f64::from(self.fps)
    }

    /// Add one encoded VP9 frame. Key frames start clusters and can be sought.
    fn block(&mut self, data: &[u8]) -> bool {
        let Some(&first) = data.first() else {
            return false;
        };
        if self.outputs >= self.inputs
            || first & 0xF0 != 0x80
            || data.len() > FILE_LIMIT as usize - 32
        {
            return false;
        }
        let key = first & 12 == 0;
        let ms = self.time_ms().round() as u32;
        if self.outputs == 0 && !key {
            return false;
        }
        let mut h = Header::new();
        if key || ms - self.cluster_time >= CLUSTER_MS {
            if !self.close_cluster() {
                return false;
            }
            if key {
                self.cues.push(Cue {
                    time: ms,
                    position: self.position - self.segment,
                });
            }
            self.cluster = self.position + h.master(id::CLUSTER) as u32;
            self.cluster_time = ms;
            h.field_uint(id::TIMESTAMP, ms);
        }
        h.tag(id::SIMPLE_BLOCK, data.len() as u32 + 4);
        // Track 1, then the time within the cluster and the key frame flag.
        h.be(0x81, 1);
        h.be((ms - self.cluster_time).into(), 2);
        h.be(if key { 0x80 } else { 0 }, 1);
        if !self.emit(&h) || !self.write(data) {
            return false;
        }
        self.outputs += 1;
        true
    }

    fn finish(&mut self) -> bool {
        if self.outputs == 0 || self.outputs != self.inputs || !self.close_cluster() {
            return false;
        }
        let mut h = Header::new();
        let cues_at = self.position - self.segment;
        let start = self.position + h.master(id::CUES) as u32;
        if !self.emit(&h) {
            return false;
        }
        for i in 0..self.cues.len() {
            let cue = &self.cues[i];
            h.n = 0;
            let point = h.master(id::CUE_POINT);
            h.field_uint(id::CUE_TIME, cue.time);
            let position = h.master(id::CUE_TRACK_POSITIONS);
            h.field_uint(id::CUE_TRACK, 1);
            h.field_uint(id::CUE_CLUSTER_POSITION, cue.position);
            h.close_master(position);
            h.close_master(point);
            if !self.emit(&h) {
                return false;
            }
        }
        let duration = self.time_ms();
        self.patch_size(start)
            && self.patch_size(self.segment)
            && self.patch(self.duration, &duration.to_be_bytes())
            && self.patch(self.cues_position, &cues_at.to_be_bytes())
            && self.file.flush()
    }
}

/// Call a COM method. Its slot is untyped, so the signature is given here.
///
/// The object must be live and the argument types must match the Windows SDK.
macro_rules! com {
    ($p:expr, $method:ident($($arg:expr => $type:ty),*) -> $result:ty) => {{
        let p = $p;
        transmute::<*mut c_void, unsafe extern "C" fn(*mut _ $(, $type)*) -> $result>(
            (*(*p).lpVtbl).$method,
        )(p $(, $arg)*)
    }};
}

/// One counted reference to a COM object, released on drop.
struct Com<T>(NonNull<T>);

impl<T> Com<T> {
    /// # Safety
    /// `p` must be null or a COM interface with a reference to give up.
    unsafe fn from_raw(p: *mut T) -> Option<Self> {
        NonNull::new(p).map(Com)
    }

    fn ptr(&self) -> *mut T {
        self.0.as_ptr()
    }
}

impl<T> Drop for Com<T> {
    fn drop(&mut self) {
        // SAFETY: every COM interface starts with the IUnknown methods, and
        // `from_raw` passed the reference to this object.
        unsafe {
            com!(self.ptr().cast::<IUnknown>(), Release() -> u32);
        }
    }
}

/// The stream of the file being saved, borrowed from the movie.
struct NativeStream(*mut IMFByteStream);

impl Output for NativeStream {
    fn write(&mut self, bytes: &[u8]) -> bool {
        let Ok(n) = u32::try_from(bytes.len()) else {
            return false;
        };
        let mut done = 0;
        // SAFETY: the movie keeps its stream until after `webm_end`. Write only
        // reads the source, although its C type is not const.
        unsafe {
            com!(self.0, Write(
                bytes.as_ptr().cast_mut() => *mut u8,
                n => u32,
                &raw mut done => *mut u32
            ) -> i32)
                >= 0
                && done == n
        }
    }

    fn seek(&mut self, position: u32) -> bool {
        // SAFETY: as for `write`.
        unsafe { com!(self.0, SetCurrentPosition(position.into() => u64) -> i32) >= 0 }
    }

    fn flush(&mut self) -> bool {
        // SAFETY: as for `write`.
        unsafe { com!(self.0, Flush() -> i32) >= 0 }
    }
}

unsafe fn send(tr: &Com<IMFTransform>, message: i32) -> bool {
    com!(tr.ptr(), ProcessMessage(message => i32, 0 => u64) -> i32) >= 0
}

/// Find a VP9 encoder. With an input type, it must also accept both types.
unsafe fn vp9_encoder(in_: *mut IMFMediaType, out: *mut IMFMediaType) -> Option<Com<IMFTransform>> {
    let mut type_ = __MIDL___MIDL_itf_mfobjects_0000_0009_0003 {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_VP90,
    };
    let mut list: *mut *mut IMFActivate = null_mut();
    let mut n = 0;
    if MFTEnumEx(
        MFT_CATEGORY_VIDEO_ENCODER,
        (MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER) as u32,
        null_mut(),
        &raw mut type_,
        &raw mut list,
        &raw mut n,
    ) < 0
    {
        return None;
    }
    let mut found = None;
    // Every entry is ours to release, including those after a match.
    for i in 0..n as usize {
        let Some(activate) = Com::from_raw(*list.add(i)) else {
            continue;
        };
        if found.is_none() {
            found = open_encoder(&activate, in_, out);
        }
    }
    CoTaskMemFree(list.cast());
    found
}

unsafe fn open_encoder(
    activate: &Com<IMFActivate>,
    in_: *mut IMFMediaType,
    out: *mut IMFMediaType,
) -> Option<Com<IMFTransform>> {
    let mut tr: *mut IMFTransform = null_mut();
    if com!(activate.ptr(), ActivateObject(
        &raw mut IID_IMFTransform => *mut _GUID,
        (&raw mut tr).cast() => *mut *mut c_void
    ) -> i32)
        < 0
    {
        return None;
    }
    let tr = Com::from_raw(tr)?;
    if !in_.is_null()
        && (com!(tr.ptr(), SetOutputType(0 => u32, out => *mut IMFMediaType, 0 => u32) -> i32) < 0
            || com!(tr.ptr(), SetInputType(0 => u32, in_ => *mut IMFMediaType, 0 => u32) -> i32)
                < 0)
    {
        std::mem::drop(tr);
        com!(activate.ptr(), ShutdownObject() -> i32);
        return None;
    }
    com!(activate.ptr(), DetachObject() -> i32);
    Some(tr)
}

#[no_mangle]
pub unsafe extern "C" fn webm_available() -> bool {
    let hr = CoInitializeEx(null_mut(), COINIT_MULTITHREADED as u32);
    let mut ready = false;
    if (hr >= 0 || hr == RPC_E_CHANGED_MODE) && MFStartup(MF_VERSION, 0) >= 0 {
        // The encoder goes away here, before its library shuts down.
        ready = vp9_encoder(null_mut(), null_mut()).is_some();
        MFShutdown();
    }
    if hr >= 0 {
        CoUninitialize();
    }
    ready
}

/// A clip being written. Callers only hold a pointer from `webm_begin`.
pub struct WebM {
    encoder: Com<IMFTransform>,
    info: _MFT_OUTPUT_STREAM_INFO,
    mux: Muxer<NativeStream>,
}

/// Provide the memory for a frame when the encoder does not bring its own.
unsafe fn output_sample(info: &_MFT_OUTPUT_STREAM_INFO) -> Option<Com<IMFSample>> {
    if info.cbSize == 0 || info.cbSize > SAMPLE_LIMIT {
        return None;
    }
    let mut buffer: *mut IMFMediaBuffer = null_mut();
    if MFCreateAlignedMemoryBuffer(info.cbSize, info.cbAlignment, &raw mut buffer) < 0 {
        return None;
    }
    let buffer = Com::from_raw(buffer)?;
    let mut sample: *mut IMFSample = null_mut();
    if MFCreateSample(&raw mut sample) < 0 {
        return None;
    }
    let sample = Com::from_raw(sample)?;
    (com!(sample.ptr(), AddBuffer(buffer.ptr() => *mut IMFMediaBuffer) -> i32) >= 0)
        .then_some(sample)
}

unsafe fn write_sample(mux: &mut Muxer<NativeStream>, sample: *mut IMFSample) -> bool {
    let mut data: *mut IMFMediaBuffer = null_mut();
    if com!(sample, ConvertToContiguousBuffer(&raw mut data => *mut *mut IMFMediaBuffer) -> i32) < 0
    {
        return false;
    }
    let Some(data) = Com::from_raw(data) else {
        return false;
    };
    let mut bytes: *mut u8 = null_mut();
    let mut size = 0;
    if com!(data.ptr(), Lock(
        &raw mut bytes => *mut *mut u8,
        null_mut() => *mut u32,
        &raw mut size => *mut u32
    ) -> i32)
        < 0
    {
        return false;
    }
    // The buffer stays locked, and so in place, while its bytes are borrowed.
    let ok = !bytes.is_null() && mux.block(slice::from_raw_parts(bytes, size as usize));
    com!(data.ptr(), Unlock() -> i32);
    ok
}

impl WebM {
    unsafe fn input(&mut self, sample: *mut IMFSample) -> i32 {
        com!(self.encoder.ptr(), ProcessInput(
            0 => u32,
            sample => *mut IMFSample,
            0 => u32
        ) -> i32)
    }

    /// Pull all pending samples before sending another frame. Finishing a clip
    /// also drains the encoder so that delayed pictures reach the file.
    unsafe fn pull_frames(&mut self) -> bool {
        let provides = (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES)
            as u32
            & self.info.dwFlags
            != 0;
        loop {
            let owned = if provides {
                None
            } else {
                let Some(sample) = output_sample(&self.info) else {
                    return false;
                };
                Some(sample)
            };
            let given = owned.as_ref().map_or(null_mut(), Com::ptr);
            let mut out = _MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: given,
                dwStatus: 0,
                pEvents: null_mut(),
            };
            let mut status = 0;
            let hr = com!(self.encoder.ptr(), ProcessOutput(
                0 => u32,
                1 => u32,
                &raw mut out => *mut _MFT_OUTPUT_DATA_BUFFER,
                &raw mut status => *mut u32
            ) -> i32);
            std::mem::drop(Com::<IMFCollection>::from_raw(out.pEvents));
            // A sample that replaced ours, or came with the output, is ours too.
            let _provided = if out.pSample == given {
                None
            } else {
                Com::from_raw(out.pSample)
            };
            let ok = hr >= 0 && !out.pSample.is_null() && write_sample(&mut self.mux, out.pSample);
            if hr == MF_E_TRANSFORM_NEED_MORE_INPUT {
                return true;
            }
            if !ok {
                return false;
            }
        }
    }

    unsafe fn end(mut self, save: bool) -> bool {
        let mut ok = false;
        if save && self.mux.inputs > 0 {
            send(&self.encoder, MFT_MESSAGE_NOTIFY_END_OF_STREAM);
            ok = send(&self.encoder, MFT_MESSAGE_COMMAND_DRAIN)
                && self.pull_frames()
                && self.mux.finish();
        }
        if !ok {
            send(&self.encoder, MFT_MESSAGE_COMMAND_FLUSH);
        }
        send(&self.encoder, MFT_MESSAGE_NOTIFY_END_STREAMING);
        ok
    }
}

#[no_mangle]
pub unsafe extern "C" fn webm_begin(
    file: *mut IMFByteStream,
    in_: *mut IMFMediaType,
    out: *mut IMFMediaType,
    w: i32,
    h: i32,
    fps: i32,
) -> *mut WebM {
    if file.is_null() || in_.is_null() || out.is_null() || fps <= 0 {
        return null_mut();
    }
    let Some(encoder) = vp9_encoder(in_, out) else {
        return null_mut();
    };
    let mut m = WebM {
        encoder,
        info: _MFT_OUTPUT_STREAM_INFO {
            dwFlags: 0,
            cbSize: 0,
            cbAlignment: 0,
        },
        mux: Muxer::new(NativeStream(file), fps),
    };
    if com!(m.encoder.ptr(), GetOutputStreamInfo(
        0 => u32,
        &raw mut m.info => *mut _MFT_OUTPUT_STREAM_INFO
    ) -> i32)
        < 0
        || !send(&m.encoder, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING)
        || !send(&m.encoder, MFT_MESSAGE_NOTIFY_START_OF_STREAM)
        || !m.mux.start(w as u32, h as u32)
    {
        m.end(false);
        return null_mut();
    }
    Box::into_raw(Box::new(m))
}

#[no_mangle]
pub unsafe extern "C" fn webm_push(m: *mut WebM, sample: *mut IMFSample) -> bool {
    let Some(m) = m.as_mut() else {
        return false;
    };
    if sample.is_null() || m.mux.inputs >= FRAME_LIMIT {
        return false;
    }
    let mut hr = m.input(sample);
    if hr == MF_E_NOTACCEPTING && m.pull_frames() {
        hr = m.input(sample);
    }
    if hr < 0 {
        return false;
    }
    m.mux.inputs += 1;
    m.pull_frames()
}

/// Finish or abandon a clip, and free it either way.
#[no_mangle]
pub unsafe extern "C" fn webm_end(m: *mut WebM, save: bool) -> bool {
    !m.is_null() && Box::from_raw(m).end(save)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in memory that accepts a limited number of writes.
    struct Memory {
        bytes: Vec<u8>,
        at: usize,
        writes: usize,
    }

    impl Output for Memory {
        fn write(&mut self, bytes: &[u8]) -> bool {
            if self.writes == 0 {
                return false;
            }
            self.writes -= 1;
            let end = self.at + bytes.len();
            self.bytes.resize(self.bytes.len().max(end), 0);
            self.bytes[self.at..end].copy_from_slice(bytes);
            self.at = end;
            true
        }

        fn seek(&mut self, position: u32) -> bool {
            self.at = position as usize;
            true
        }

        fn flush(&mut self) -> bool {
            true
        }
    }

    fn muxer(fps: i32, writes: usize) -> Muxer<Memory> {
        let file = Memory {
            bytes: Vec::new(),
            at: 0,
            writes,
        };
        Muxer::new(file, fps)
    }

    /// Forty seconds at one frame a second, with key frames at 0 and 35.
    fn clip(writes: usize) -> Option<Vec<u8>> {
        let mut m = muxer(1, writes);
        let mut ok = m.start(640, 360);
        for i in 0..40u8 {
            m.inputs += 1;
            let first = if i == 0 || i == 35 { 0x82 } else { 0x86 };
            let mut data = vec![i; 100 + usize::from(i) * 10];
            data[0] = first;
            ok = ok && m.block(&data);
        }
        (ok && m.finish()).then_some(m.file.bytes)
    }

    /// Split elements into their number, place and data.
    fn elements(bytes: &[u8]) -> Vec<(u32, usize, &[u8])> {
        let mut found = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let n = bytes[at].leading_zeros() as usize + 1;
            let code = bytes[at..at + n]
                .iter()
                .fold(0, |x, &b| x << 8 | u32::from(b));
            let start = at + n;
            let n = bytes[start].leading_zeros() as usize + 1;
            let size = number(&bytes[start..start + n]) & ((1 << (7 * n)) - 1);
            let data = start + n;
            found.push((code, at, &bytes[data..data + size as usize]));
            at = data + size as usize;
        }
        assert_eq!(at, bytes.len());
        found
    }

    fn number(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0, |x, &b| x << 8 | u64::from(b))
    }

    fn child<'a>(bytes: &'a [u8], code: u32) -> &'a [u8] {
        elements(bytes).iter().find(|e| e.0 == code).unwrap().2
    }

    #[test]
    fn container_sizes_and_seek_positions_are_consistent() {
        let file = clip(usize::MAX).unwrap();
        let top = elements(&file);
        assert_eq!([top[0].0, top[1].0], [id::EBML, id::SEGMENT]);
        assert_eq!(top.len(), 2);
        assert_eq!(child(top[0].2, id::DOC_TYPE), b"webm");
        let segment = elements(top[1].2);
        let codes: Vec<u32> = segment.iter().map(|e| e.0).collect();
        let mut expected = vec![id::SEEK_HEAD, id::INFO, id::TRACKS];
        expected.extend([id::CLUSTER, id::CLUSTER, id::CLUSTER, id::CUES]);
        assert_eq!(codes, expected);
        for (_, _, seek) in elements(segment[0].2) {
            let code = number(child(seek, id::SEEK_ID)) as u32;
            let at = number(child(seek, id::SEEK_POSITION)) as usize;
            assert!(segment.iter().any(|e| e.0 == code && e.1 == at));
        }
        let duration = number(child(segment[1].2, id::DURATION));
        assert_eq!(f64::from_bits(duration), 40000.0);
        let track = child(segment[2].2, id::TRACK_ENTRY);
        assert_eq!(number(child(track, id::DEFAULT_DURATION)), 1000000000);
        assert_eq!(child(track, id::CODEC_PRIVATE), VP9_FEATURES);
        let video = child(track, id::VIDEO);
        assert_eq!(number(child(video, id::PIXEL_WIDTH)), 640);
        assert_eq!(number(child(video, id::PIXEL_HEIGHT)), 360);
        let mut frame = 0;
        for ((_, _, cluster), start) in segment[3..6].iter().zip([0, 30000, 35000]) {
            assert_eq!(number(child(cluster, id::TIMESTAMP)), start);
            for (_, _, block) in elements(cluster).iter().filter(|e| e.0 == id::SIMPLE_BLOCK) {
                assert_eq!(block.len(), 104 + frame * 10);
                assert_eq!(start + number(&block[1..3]), frame as u64 * 1000);
                assert_eq!(block[3] == 0x80, frame == 0 || frame == 35);
                frame += 1;
            }
        }
        assert_eq!(frame, 40);
        let cues = elements(segment[6].2);
        assert_eq!(cues.len(), 2);
        for ((_, _, cue), (time, cluster)) in cues.iter().zip([(0, 3), (35000, 5)]) {
            assert_eq!(number(child(cue, id::CUE_TIME)), time);
            let place = child(cue, id::CUE_TRACK_POSITIONS);
            let at = number(child(place, id::CUE_CLUSTER_POSITION)) as usize;
            assert_eq!(at, segment[cluster].1);
        }
    }

    #[test]
    fn every_failed_write_fails_the_clip() {
        let mut needed = 0;
        while clip(needed).is_none() {
            needed += 1;
        }
        // The header, its two patches and 40 pairs of writes, then the rest.
        assert!((83..120).contains(&needed));
    }

    #[test]
    fn frames_out_of_order_or_damaged_are_refused() {
        let mut m = muxer(30, usize::MAX);
        assert!(m.start(320, 240));
        assert!(!m.block(&[0x82]));
        m.inputs = 2;
        assert!(!m.finish());
        assert!(!m.block(&[]));
        assert!(!m.block(&[0x42]));
        assert!(!m.block(&[0x86]));
        assert_eq!(m.file.bytes.len(), m.position as usize);
        assert!(m.block(&[0x82]));
        assert!(!m.finish());
        assert!(m.block(&[0x86]));
        assert!(!m.block(&[0x86]));
        assert!(m.finish());
        m.position = FILE_LIMIT;
        assert!(!m.write(&[0]));
        assert!(!m.patch(FILE_LIMIT - 1, &[0; 4]));
    }

    #[test]
    fn headers_use_short_sizes_and_stay_within_their_buffer() {
        for (size, expected) in [
            (0, &[0xA3, 0x80][..]),
            (126, &[0xA3, 0xFE]),
            (127, &[0xA3, 0x40, 0x7F]),
            (16382, &[0xA3, 0x7F, 0xFE]),
            (16383, &[0xA3, 0x20, 0x3F, 0xFF]),
            (u32::MAX, &[0xA3, 0x08, 0xFF, 0xFF, 0xFF, 0xFF]),
        ] {
            let mut h = Header::new();
            h.tag(id::SIMPLE_BLOCK, size);
            assert_eq!(&h.bytes[..h.n], expected);
        }
        assert_eq!(
            [0, 255, 256, 65536, u32::MAX].map(bytes_required),
            [1, 1, 2, 3, 4]
        );
        let mut h = Header::new();
        h.append(&[0; 1020]);
        h.be(1, 4);
        assert!(!h.failed && h.n == 1024);
        h.be(1, 1);
        assert!(h.failed && h.n == 1024);
        h.close_master(8);
        assert!(h.failed);
        assert!(!muxer(30, usize::MAX).emit(&h));
    }
}
