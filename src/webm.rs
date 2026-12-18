use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Cue {
    pub time: u32,
    pub position: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct WebM {
    pub encoder: *mut IMFTransform,
    pub file: *mut IMFByteStream,
    pub info: _MFT_OUTPUT_STREAM_INFO,
    pub position: u32,
    pub segment: u32,
    pub cluster: u32,
    pub cluster_time: u32,
    pub duration: u32,
    pub cues_position: u32,
    cues: *mut Cue,
    pub count: i32,
    pub fps: i32,
    pub inputs: i32,
    pub outputs: i32,
}
unsafe fn vp9_encoder(in_: *mut IMFMediaType, out: *mut IMFMediaType) -> *mut IMFTransform {
    let mut type_: __MIDL___MIDL_itf_mfobjects_0000_0009_0003 =
        __MIDL___MIDL_itf_mfobjects_0000_0009_0003 {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_VP90,
        };
    let mut list: *mut *mut IMFActivate = null_mut::<*mut IMFActivate>();
    let mut n: u32 = 0u32;
    if (MFTEnumEx(
        MFT_CATEGORY_VIDEO_ENCODER,
        (MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER) as u32,
        null_mut::<__MIDL___MIDL_itf_mfobjects_0000_0009_0003>(),
        &raw mut type_,
        &raw mut list,
        &raw mut n,
    ) < 0)
    {
        return null_mut::<IMFTransform>();
    }
    let mut tr: *mut IMFTransform = null_mut::<IMFTransform>();
    {
        let mut i: u32 = 0u32;
        while i < n {
            {
                if (tr.is_null()
                    && transmute::<
                        *mut c_void,
                        unsafe extern "C" fn(*mut IMFActivate, *mut _GUID, *mut *mut c_void) -> i32,
                    >((*(*(*list.offset(i as isize))).lpVtbl).ActivateObject)(
                        *list.offset(i as isize),
                        &raw mut IID_IMFTransform,
                        &raw mut tr as *mut *mut c_void,
                    ) >= 0)
                {
                    if !in_.is_null()
                        && (transmute::<
                            *mut c_void,
                            unsafe extern "C" fn(
                                *mut IMFTransform,
                                u32,
                                *mut IMFMediaType,
                                u32,
                            ) -> i32,
                        >((*(*tr).lpVtbl).SetOutputType)(
                            tr, 0u32, out, 0u32
                        ) < 0
                            || transmute::<
                                *mut c_void,
                                unsafe extern "C" fn(
                                    *mut IMFTransform,
                                    u32,
                                    *mut IMFMediaType,
                                    u32,
                                ) -> i32,
                            >((*(*tr).lpVtbl).SetInputType)(
                                tr, 0u32, in_, 0u32
                            ) < 0)
                    {
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform) -> u32>(
                            (*(*tr).lpVtbl).Release,
                        )(tr);
                        tr = null_mut::<IMFTransform>();
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFActivate) -> i32>(
                            (*(*(*list.offset(i as isize))).lpVtbl).ShutdownObject,
                        )(*list.offset(i as isize));
                    } else {
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFActivate) -> i32>(
                            (*(*(*list.offset(i as isize))).lpVtbl).DetachObject,
                        )(*list.offset(i as isize));
                    }
                }
                transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFActivate) -> u32>(
                    (*(*(*list.offset(i as isize))).lpVtbl).Release,
                )(*list.offset(i as isize));
            }
            i += 1;
        }
    }
    CoTaskMemFree(list as *mut c_void);
    return tr;
}

#[no_mangle]
pub unsafe extern "C" fn webm_available() -> bool {
    let hr: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_MULTITHREADED as u32);
    let mut ready: bool = false;
    if ((hr >= 0 || hr == (2147549446u32 as i32))
        && MFStartup((((2 << 16) | 112) as u32), 0u32) >= 0)
    {
        let tr: *mut IMFTransform =
            vp9_encoder(null_mut::<IMFMediaType>(), null_mut::<IMFMediaType>());
        if !tr.is_null() {
            transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform) -> u32>(
                (*(*tr).lpVtbl).Release,
            )(tr);
            ready = true;
        }
        MFShutdown();
    }
    if hr >= 0 {
        CoUninitialize();
    }
    return ready;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Header {
    pub bytes: [u8; 1024],
    pub n: u32,
    pub failed: bool,
}
unsafe fn append_data(h: *mut Header, src: *mut c_void, n: u32) {
    if ((n as usize) > size_of::<[u8; 1024]>() - ((*h).n as usize)) {
        (*h).failed = true;
        return;
    }
    memcpy(
        (&raw mut (*h).bytes as *mut u8).offset((*h).n as isize) as *mut c_void,
        src,
        n as usize,
    );
    (*h).n += n;
}

unsafe fn be(h: *mut Header, mut x: u64, n: i32) {
    let mut raw: [u8; 8] = [0; 8];
    {
        let mut i: i32 = n - 1;
        while i >= 0 {
            {
                (*(&raw mut raw as *mut u8).offset(i as isize)) = x as u8;
                x >>= 8;
            }
            i -= 1;
        }
    }
    append_data(h, (&raw mut raw as *mut u8) as *mut c_void, n as u32);
}

unsafe fn bytes_required(mut x: u64) -> i32 {
    let mut n: i32 = 1;
    while {
        let place = &raw mut x;
        *place = (*place) >> 8;
        *place
    } != 0u64
    {
        n += 1;
    }
    return n;
}

unsafe fn tag(h: *mut Header, code: u32, size0: u32) {
    be(h, code as u64, bytes_required(code as u64));
    let mut n: i32 = 1;
    while ((size0 as u64) >= (1u64 << (7 * n)) - 1u64) {
        n += 1;
    }
    be(h, ((size0 as u64) | (1u64 << (7 * n))), n);
}

unsafe fn field_bytes(h: *mut Header, code: u32, p: *mut c_void, n: u32) {
    tag(h, code, n);
    append_data(h, p, n);
}

unsafe fn field_uint(h: *mut Header, code: u32, v0: u32) {
    let n: i32 = bytes_required(v0 as u64);
    tag(h, code, n as u32);
    be(h, v0 as u64, n);
}

unsafe fn master(h: *mut Header, code: u32) -> u32 {
    be(h, code as u64, bytes_required(code as u64));
    be(h, 0u64, 8);
    return (*h).n;
}

unsafe fn close_master(h: *mut Header, start: u32) {
    if (((*h).failed as i32) != 0 || start < 8u32 || start > (*h).n) {
        (*h).failed = true;
        return;
    }
    let end0: u32 = (*h).n;
    (*h).n = start - 8u32;
    be(h, ((1u64 << 56) | ((end0 - start) as u64)), 8);
    (*h).n = end0;
}

unsafe fn write_bytes(m: *mut WebM, p: *mut c_void, n: u32) -> bool {
    let mut done: u32 = 0u32;
    if ((n as u64) > 512u64 * 1024u64 * 1024u64 - ((*m).position as u64)
        || transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFByteStream, *mut u8, u32, *mut u32) -> i32,
        >((*(*(*m).file).lpVtbl).Write)((*m).file, p as *mut u8, n, &raw mut done)
            < 0
        || done != n)
    {
        return false;
    }
    (*m).position += n;
    return true;
}

unsafe fn emit(m: *mut WebM, h: *mut Header) -> bool {
    return !(*h).failed
        && (write_bytes(m, (&raw mut (*h).bytes as *mut u8) as *mut c_void, (*h).n) as i32) != 0;
}

unsafe fn patch_be(m: *mut WebM, at0: u32, v0: u64, n: i32) -> bool {
    let mut h: Header = zeroed::<Header>();
    be(&raw mut h, v0, n);
    let mut done: u32 = 0u32;
    return ((at0 as u64) + (h.n as u64) <= ((*m).position as u64)
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFByteStream, u64) -> i32>(
            (*(*(*m).file).lpVtbl).SetCurrentPosition,
        )((*m).file, at0 as u64)
            >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFByteStream, *mut u8, u32, *mut u32) -> i32,
        >((*(*(*m).file).lpVtbl).Write)(
            (*m).file,
            &raw mut h.bytes as *mut u8,
            h.n,
            &raw mut done,
        ) >= 0
        && done == h.n
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFByteStream, u64) -> i32>(
            (*(*(*m).file).lpVtbl).SetCurrentPosition,
        )((*m).file, (*m).position as u64)
            >= 0);
}

unsafe fn seek_entry(h: *mut Header, code: u32) -> u32 {
    let seek: u32 = master(h, 19899u32);
    tag(h, 21419u32, 4u32);
    be(h, code as u64, 4);
    tag(h, 21420u32, 4u32);
    let pos: u32 = (*h).n;
    be(h, 0u64, 4);
    close_master(h, seek);
    return pos;
}

unsafe fn start_file(m: *mut WebM, w: i32, height: i32) -> bool {
    let mut h: Header = zeroed::<Header>();
    let ebml: u32 = master(&raw mut h, 440786851u32);
    field_uint(&raw mut h, 17030u32, 1u32);
    field_uint(&raw mut h, 17143u32, 1u32);
    field_uint(&raw mut h, 17138u32, 4u32);
    field_uint(&raw mut h, 17139u32, 8u32);
    field_bytes(
        &raw mut h,
        17026u32,
        c"webm".as_ptr().cast_mut() as *mut c_void,
        4u32,
    );
    field_uint(&raw mut h, 17031u32, 4u32);
    field_uint(&raw mut h, 17029u32, 2u32);
    close_master(&raw mut h, ebml);
    (*m).segment = master(&raw mut h, 408125543u32);
    let head: u32 = master(&raw mut h, 290298740u32);
    let info_pos: u32 = seek_entry(&raw mut h, 357149030u32);
    let track_pos: u32 = seek_entry(&raw mut h, 374648427u32);
    (*m).cues_position = seek_entry(&raw mut h, 475249515u32);
    close_master(&raw mut h, head);
    let info_at: u32 = h.n - (*m).segment;
    let info: u32 = master(&raw mut h, 357149030u32);
    field_uint(&raw mut h, 2807729u32, 1000000u32);
    field_bytes(
        &raw mut h,
        19840u32,
        c"Open Architect".as_ptr().cast_mut() as *mut c_void,
        14u32,
    );
    field_bytes(
        &raw mut h,
        22337u32,
        c"Open Architect".as_ptr().cast_mut() as *mut c_void,
        14u32,
    );
    tag(&raw mut h, 17545u32, 8u32);
    (*m).duration = h.n;
    be(&raw mut h, 0u64, 8);
    close_master(&raw mut h, info);
    let track_at: u32 = h.n - (*m).segment;
    let tracks: u32 = master(&raw mut h, 374648427u32);
    let entry: u32 = master(&raw mut h, 174u32);
    field_uint(&raw mut h, 215u32, 1u32);
    field_uint(&raw mut h, 29637u32, 1u32);
    field_uint(&raw mut h, 131u32, 1u32);
    field_uint(&raw mut h, 156u32, 0u32);
    field_uint(
        &raw mut h,
        2352003u32,
        round(1000000000.0f64 / ((*m).fps as f64)) as u32,
    );
    field_bytes(
        &raw mut h,
        134u32,
        c"V_VP9".as_ptr().cast_mut() as *mut c_void,
        5u32,
    );
    static mut features: [u8; 9] = unsafe { [1u8, 1u8, 0u8, 3u8, 1u8, 8u8, 4u8, 1u8, 0u8] };
    field_bytes(
        &raw mut h,
        25506u32,
        (&raw mut features as *mut u8) as *mut c_void,
        (size_of::<[u8; 9]>() as u32),
    );
    let video: u32 = master(&raw mut h, 224u32);
    field_uint(&raw mut h, 176u32, w as u32);
    field_uint(&raw mut h, 186u32, height as u32);
    close_master(&raw mut h, video);
    close_master(&raw mut h, entry);
    close_master(&raw mut h, tracks);
    return (emit(m, &raw mut h) as i32) != 0
        && (patch_be(m, info_pos, info_at as u64, 4) as i32) != 0
        && (patch_be(m, track_pos, track_at as u64, 4) as i32) != 0;
}

unsafe fn close_cluster(m: *mut WebM) -> bool {
    return ((*m).cluster == 0
        || (patch_be(
            m,
            (*m).cluster - 8u32,
            ((1u64 << 56) | (((*m).position - (*m).cluster) as u64)),
            8,
        ) as i32)
            != 0);
}

unsafe fn webm_block(m: *mut WebM, data: *mut u8, length0: u32) -> bool {
    if length0 == 0
        || (*m).outputs >= (*m).inputs
        || ((*data.offset(0isize) as i32) & 240) != 128
        || (length0 as u64) > 512u64 * 1024u64 * 1024u64 - 32u64
    {
        return false;
    }
    let key: bool = ((*data.offset(0isize) as i32) & 12) == 0;
    let ms: u32 = round((1000.0f64 * ((*m).outputs as f64)) / ((*m).fps as f64)) as u32;
    if (*m).outputs == 0 && !key {
        return false;
    }
    let mut h: Header = zeroed::<Header>();
    if (key as i32) != 0 || ms - (*m).cluster_time >= 30000u32 {
        if !close_cluster(m) {
            return false;
        }
        if key {
            if ((*m).count % 64) == 0 {
                (*m).cues = (resize(
                    (*m).cues as *mut c_void,
                    ((((*m).count as usize) + 64usize) * size_of::<Cue>()),
                ) as *mut Cue);
            }
            (*(*m).cues.offset({
                let place = &raw mut (*m).count;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Cue {
                time: ms,
                position: (*m).position - (*m).segment,
            };
        }
        (*m).cluster = (*m).position + master(&raw mut h, 524531317u32);
        (*m).cluster_time = ms;
        field_uint(&raw mut h, 231u32, ms);
    }
    tag(&raw mut h, 163u32, length0 + 4u32);
    be(&raw mut h, 129u64, 1);
    be(&raw mut h, (ms - (*m).cluster_time) as u64, 2);
    be(
        &raw mut h,
        (if (key as i32) != 0 { 128 } else { 0 }) as u64,
        1,
    );
    if !emit(m, &raw mut h) || !write_bytes(m, data as *mut c_void, length0) {
        return false;
    }
    (*m).outputs += 1;
    return true;
}

unsafe fn finish_file(m: *mut WebM) -> bool {
    if (*m).outputs == 0 || (*m).outputs != (*m).inputs || !close_cluster(m) {
        return false;
    }
    let mut h: Header = zeroed::<Header>();
    let cues_at: u32 = (*m).position - (*m).segment;
    let start: u32 = (*m).position + master(&raw mut h, 475249515u32);
    if !emit(m, &raw mut h) {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < (*m).count {
            {
                h.n = 0u32;
                let point0: u32 = master(&raw mut h, 187u32);
                field_uint(&raw mut h, 179u32, (*(*m).cues.offset(i as isize)).time);
                let pos: u32 = master(&raw mut h, 183u32);
                field_uint(&raw mut h, 247u32, 1u32);
                field_uint(&raw mut h, 241u32, (*(*m).cues.offset(i as isize)).position);
                close_master(&raw mut h, pos);
                close_master(&raw mut h, point0);
                if !emit(m, &raw mut h) {
                    return false;
                }
            }
            i += 1;
        }
    }
    let mut duration: f64 = (1000.0f64 * ((*m).outputs as f64)) / ((*m).fps as f64);
    let mut bits: u64 = 0;
    memcpy(
        &raw mut bits as *mut c_void,
        &raw mut duration as *mut c_void,
        size_of::<u64>(),
    );
    return ((patch_be(
        m,
        start - 8u32,
        ((1u64 << 56) | (((*m).position - start) as u64)),
        8,
    ) as i32)
        != 0
        && (patch_be(
            m,
            (*m).segment - 8u32,
            ((1u64 << 56) | (((*m).position - (*m).segment) as u64)),
            8,
        ) as i32)
            != 0
        && (patch_be(m, (*m).duration, bits, 8) as i32) != 0
        && (patch_be(m, (*m).cues_position, cues_at as u64, 4) as i32) != 0
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFByteStream) -> i32>(
            (*(*(*m).file).lpVtbl).Flush,
        )((*m).file)
            >= 0);
}

/* Pull all pending samples before sending another frame. Finishing a clip also
drains the encoder so that delayed pictures reach the file. */

unsafe fn pull_frames(m: *mut WebM) -> bool {
    loop {
        let mut out: _MFT_OUTPUT_DATA_BUFFER = zeroed::<_MFT_OUTPUT_DATA_BUFFER>();
        let mut status0: u32 = 0u32;
        let mut owned: *mut IMFSample = null_mut::<IMFSample>();
        if ((*m).info.dwFlags
            & ((MFT_OUTPUT_STREAM_PROVIDES_SAMPLES | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES) as u32))
            == 0
        {
            let mut buffer: *mut IMFMediaBuffer = null_mut::<IMFMediaBuffer>();
            if ((*m).info.cbSize == 0
                || (*m).info.cbSize > ((64 * 1024 * 1024) as u32)
                || MFCreateAlignedMemoryBuffer(
                    (*m).info.cbSize,
                    (*m).info.cbAlignment,
                    &raw mut buffer,
                ) < 0)
            {
                return false;
            }
            let ok: bool = MFCreateSample(&raw mut owned) >= 0
                && transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut IMFSample, *mut IMFMediaBuffer) -> i32,
                >((*(*owned).lpVtbl).AddBuffer)(owned, buffer)
                    >= 0;
            transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaBuffer) -> u32>(
                (*(*buffer).lpVtbl).Release,
            )(buffer);
            if !ok {
                if !owned.is_null() {
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSample) -> u32>(
                        (*(*owned).lpVtbl).Release,
                    )(owned);
                }
                return false;
            }
            out.pSample = owned;
        }
        let hr: i32 = transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut IMFTransform,
                u32,
                u32,
                *mut _MFT_OUTPUT_DATA_BUFFER,
                *mut u32,
            ) -> i32,
        >((*(*(*m).encoder).lpVtbl).ProcessOutput)(
            (*m).encoder,
            0u32,
            1u32,
            &raw mut out,
            &raw mut status0,
        );
        if !out.pEvents.is_null() {
            transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFCollection) -> u32>(
                (*(*out.pEvents).lpVtbl).Release,
            )(out.pEvents);
        }
        let mut ok: bool = false;
        if hr >= 0 && !out.pSample.is_null() {
            let mut data: *mut IMFMediaBuffer = null_mut::<IMFMediaBuffer>();
            if transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut IMFSample, *mut *mut IMFMediaBuffer) -> i32,
            >((*(*out.pSample).lpVtbl).ConvertToContiguousBuffer)(
                out.pSample, &raw mut data
            ) >= 0
            {
                let mut bytes: *mut u8 = null_mut::<u8>();
                let mut size0: u32 = 0u32;
                if transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(
                        *mut IMFMediaBuffer,
                        *mut *mut u8,
                        *mut u32,
                        *mut u32,
                    ) -> i32,
                >((*(*data).lpVtbl).Lock)(
                    data, &raw mut bytes, null_mut::<u32>(), &raw mut size0
                ) >= 0
                {
                    ok = webm_block(m, bytes, size0);
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaBuffer) -> i32>(
                        (*(*data).lpVtbl).Unlock,
                    )(data);
                }
                transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFMediaBuffer) -> u32>(
                    (*(*data).lpVtbl).Release,
                )(data);
            }
        }
        if !owned.is_null() {
            transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSample) -> u32>(
                (*(*owned).lpVtbl).Release,
            )(owned);
        }
        if !out.pSample.is_null() && out.pSample != owned {
            transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFSample) -> u32>(
                (*(*out.pSample).lpVtbl).Release,
            )(out.pSample);
        }
        if hr == (3222105458u32 as i32) {
            return true;
        }
        if !ok {
            return false;
        }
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
        return null_mut::<WebM>();
    }
    let m: *mut WebM = (calloc(1usize, size_of::<WebM>()) as *mut WebM);
    if m.is_null() {
        return null_mut::<WebM>();
    }
    (*m).file = file;
    (*m).fps = fps;
    (*m).encoder = vp9_encoder(in_, out);
    if (*m).encoder.is_null()
        || transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFTransform, u32, *mut _MFT_OUTPUT_STREAM_INFO) -> i32,
        >((*(*(*m).encoder).lpVtbl).GetOutputStreamInfo)(
            (*m).encoder, 0u32, &raw mut (*m).info
        ) < 0
        || transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform, i32, u64) -> i32>(
            (*(*(*m).encoder).lpVtbl).ProcessMessage,
        )((*m).encoder, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0u64)
            < 0
        || transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform, i32, u64) -> i32>(
            (*(*(*m).encoder).lpVtbl).ProcessMessage,
        )((*m).encoder, MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0u64)
            < 0
        || !start_file(m, w, h)
    {
        webm_end(m, false);
        return null_mut::<WebM>();
    }
    return m;
}

#[no_mangle]
pub unsafe extern "C" fn webm_push(m: *mut WebM, sample: *mut IMFSample) -> bool {
    if m.is_null() || sample.is_null() || (*m).inputs >= 18000 {
        return false;
    }
    let mut hr: i32 =
        transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFTransform, u32, *mut IMFSample, u32) -> i32,
        >((*(*(*m).encoder).lpVtbl).ProcessInput)((*m).encoder, 0u32, sample, 0u32);
    if hr == (3222091445u32 as i32) && (pull_frames(m) as i32) != 0 {
        hr = transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IMFTransform, u32, *mut IMFSample, u32) -> i32,
        >((*(*(*m).encoder).lpVtbl).ProcessInput)((*m).encoder, 0u32, sample, 0u32);
    }
    if hr < 0 {
        return false;
    }
    (*m).inputs += 1;
    return pull_frames(m);
}

#[no_mangle]
pub unsafe extern "C" fn webm_end(m: *mut WebM, save: bool) -> bool {
    if m.is_null() {
        return false;
    }
    let mut ok: bool = false;
    if !(*m).encoder.is_null() {
        if (save as i32) != 0 && (*m).inputs > 0 {
            transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform, i32, u64) -> i32>(
                (*(*(*m).encoder).lpVtbl).ProcessMessage,
            )((*m).encoder, MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0u64);
            ok = (transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform, i32, u64) -> i32>(
                (*(*(*m).encoder).lpVtbl).ProcessMessage,
            )((*m).encoder, MFT_MESSAGE_COMMAND_DRAIN, 0u64)
                >= 0
                && (pull_frames(m) as i32) != 0
                && (finish_file(m) as i32) != 0);
        }
        if !ok {
            transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform, i32, u64) -> i32>(
                (*(*(*m).encoder).lpVtbl).ProcessMessage,
            )((*m).encoder, MFT_MESSAGE_COMMAND_FLUSH, 0u64);
        }
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform, i32, u64) -> i32>(
            (*(*(*m).encoder).lpVtbl).ProcessMessage,
        )((*m).encoder, MFT_MESSAGE_NOTIFY_END_STREAMING, 0u64);
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IMFTransform) -> u32>(
            (*(*(*m).encoder).lpVtbl).Release,
        )((*m).encoder);
    }
    free((*m).cues as *mut c_void);
    free(m as *mut c_void);
    return ok;
}
