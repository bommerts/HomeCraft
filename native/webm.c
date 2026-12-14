#define COBJMACROS
#include "desktop.h"
#include <mfapi.h>
#include <mfidl.h>
#include <mferror.h>

/* Video-only WebM. The Media Foundation VP9 encoder supplies the elementary
   stream. Write one cluster at a time and retain only the key frame index. */
typedef struct {
    DWORD time, position;
} Cue;

struct WebM {
    IMFTransform *encoder;
    IMFByteStream *file;
    MFT_OUTPUT_STREAM_INFO info;
    DWORD position, segment, cluster, cluster_time, duration, cues_position;
    Cue *cues;
    int count, fps, inputs, outputs;
};

static IMFTransform *vp9_encoder(IMFMediaType *in, IMFMediaType *out) {
    MFT_REGISTER_TYPE_INFO type = {MFMediaType_Video, MFVideoFormat_VP90};
    IMFActivate **list = NULL;
    UINT32 n = 0;
    if (FAILED(MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER, NULL,
                         &type, &list, &n)))
        return NULL;
    IMFTransform *tr = NULL;
    for (UINT32 i = 0; i < n; i++) {
        if (!tr && SUCCEEDED(IMFActivate_ActivateObject(list[i], &IID_IMFTransform, (void **)&tr))) {
            if (in && (FAILED(IMFTransform_SetOutputType(tr, 0, out, 0)) ||
                       FAILED(IMFTransform_SetInputType(tr, 0, in, 0)))) {
                IMFTransform_Release(tr);
                tr = NULL;
                IMFActivate_ShutdownObject(list[i]);
            } else
                IMFActivate_DetachObject(list[i]);
        }
        IMFActivate_Release(list[i]);
    }
    CoTaskMemFree(list);
    return tr;
}
bool webm_available(void) {
    HRESULT hr = CoInitializeEx(NULL, COINIT_MULTITHREADED);
    bool ready = false;
    if ((SUCCEEDED(hr) || hr == RPC_E_CHANGED_MODE) && SUCCEEDED(MFStartup(MF_VERSION, MFSTARTUP_FULL))) {
        IMFTransform *tr = vp9_encoder(NULL, NULL);
        if (tr) {
            IMFTransform_Release(tr);
            ready = true;
        }
        MFShutdown();
    }
    if (SUCCEEDED(hr))
        CoUninitialize();
    return ready;
}

/* EBML integers are big endian. A fixed eight-byte size lets us finalize a
   master element by seeking to its header, even for the largest allowed clip. */
typedef struct {
    BYTE bytes[1024];
    DWORD n;
    bool failed;
} Header;
static void append_data(Header *h, const void *src, DWORD n) {
    if (n > sizeof h->bytes - h->n) {
        h->failed = true;
        return;
    }
    memcpy(h->bytes + h->n, src, n);
    h->n += n;
}
static void be(Header *h, UINT64 x, int n) {
    BYTE raw[8];
    for (int i = n - 1; i >= 0; --i) {
        raw[i] = (BYTE)x;
        x >>= 8;
    }
    append_data(h, raw, (DWORD)n);
}
static int bytes_required(UINT64 x) {
    int n = 1;
    while ((x >>= 8) != 0)
        ++n;
    return n;
}
static void tag(Header *h, DWORD code, DWORD size0) {
    be(h, code, bytes_required(code));
    int n = 1;
    while (size0 >= ((1ull << (7 * n)) - 1))
        n++;
    be(h, size0 | (1ull << (7 * n)), n);
}
static void field_bytes(Header *h, DWORD code, const void *p, DWORD n) {
    tag(h, code, n);
    append_data(h, p, n);
}
static void field_uint(Header *h, DWORD code, DWORD v0) {
    int n = bytes_required(v0);
    tag(h, code, (DWORD)n);
    be(h, v0, n);
}
static DWORD master(Header *h, DWORD code) {
    be(h, code, bytes_required(code));
    be(h, 0, 8);
    return h->n;
}
static void close_master(Header *h, DWORD start) {
    if (h->failed || start < 8 || start > h->n) {
        h->failed = true;
        return;
    }
    DWORD end0 = h->n;
    h->n = start - 8;
    be(h, (1ull << 56) | (end0 - start), 8);
    h->n = end0;
}
static bool write_bytes(WebM *m, const void *p, DWORD n) {
    ULONG done = 0;
    if (n > MAX_VIDEO - m->position || FAILED(IMFByteStream_Write(m->file, (const BYTE *)p, n, &done)) ||
        done != n)
        return false;
    m->position += n;
    return true;
}
static bool emit(WebM *m, Header *h) {
    return !h->failed && write_bytes(m, h->bytes, h->n);
}
static bool patch_be(WebM *m, DWORD at0, UINT64 v0, int n) {
    Header h = {0};
    be(&h, v0, n);
    ULONG done = 0;
    return (uint64_t)at0 + h.n <= m->position && SUCCEEDED(IMFByteStream_SetCurrentPosition(m->file, at0)) &&
           SUCCEEDED(IMFByteStream_Write(m->file, h.bytes, h.n, &done)) && done == h.n &&
           SUCCEEDED(IMFByteStream_SetCurrentPosition(m->file, m->position));
}
static DWORD seek_entry(Header *h, DWORD code) {
    DWORD seek = master(h, 0x4dbb);
    tag(h, 0x53ab, 4);
    be(h, code, 4);
    tag(h, 0x53ac, 4);
    DWORD pos = h->n;
    be(h, 0, 4);
    close_master(h, seek);
    return pos;
}
static bool start_file(WebM *m, int w, int height) {
    Header h = {0};
    DWORD ebml = master(&h, 0x1a45dfa3);
    field_uint(&h, 0x4286, 1);
    field_uint(&h, 0x42f7, 1);
    field_uint(&h, 0x42f2, 4);
    field_uint(&h, 0x42f3, 8);
    field_bytes(&h, 0x4282, "webm", 4);
    field_uint(&h, 0x4287, 4);
    field_uint(&h, 0x4285, 2);
    close_master(&h, ebml);
    m->segment = master(&h, 0x18538067);
    DWORD head = master(&h, 0x114d9b74);
    DWORD info_pos = seek_entry(&h, 0x1549a966), track_pos = seek_entry(&h, 0x1654ae6b);
    m->cues_position = seek_entry(&h, 0x1c53bb6b);
    close_master(&h, head);
    DWORD info_at = h.n - m->segment;
    DWORD info = master(&h, 0x1549a966);
    field_uint(&h, 0x2ad7b1, 1000000);
    field_bytes(&h, 0x4d80, "Open Architect", 14);
    field_bytes(&h, 0x5741, "Open Architect", 14);
    tag(&h, 0x4489, 8);
    m->duration = h.n;
    be(&h, 0, 8);
    close_master(&h, info);
    DWORD track_at = h.n - m->segment;
    DWORD tracks = master(&h, 0x1654ae6b), entry = master(&h, 0xae);
    field_uint(&h, 0xd7, 1);
    field_uint(&h, 0x73c5, 1);
    field_uint(&h, 0x83, 1);
    field_uint(&h, 0x9c, 0);
    field_uint(&h, 0x23e383, (DWORD)round(1e9 / m->fps));
    field_bytes(&h, 0x86, "V_VP9", 5);
    /* Profile 0, 8-bit 4:2:0 input. */
    static const BYTE features[] = {1, 1, 0, 3, 1, 8, 4, 1, 0};
    field_bytes(&h, 0x63a2, features, sizeof features);
    DWORD video = master(&h, 0xe0);
    field_uint(&h, 0xb0, (DWORD)w);
    field_uint(&h, 0xba, (DWORD)height);
    close_master(&h, video);
    close_master(&h, entry);
    close_master(&h, tracks);
    return emit(m, &h) && patch_be(m, info_pos, info_at, 4) && patch_be(m, track_pos, track_at, 4);
}
static bool close_cluster(WebM *m) {
    return !m->cluster || patch_be(m, m->cluster - 8, (1ull << 56) | (m->position - m->cluster), 8);
}
static bool webm_block(WebM *m, const BYTE *data, DWORD length0) {
    if (!length0 || m->outputs >= m->inputs || (data[0] & 0xf0) != 0x80 || length0 > MAX_VIDEO - 32)
        return false;
    bool key = (data[0] & 0x0c) == 0;
    DWORD ms = (DWORD)round(1000. * m->outputs / m->fps);
    if (!m->outputs && !key)
        return false;
    Header h = {0};
    if (key || ms - m->cluster_time >= 30000) {
        if (!close_cluster(m))
            return false;
        if (key) {
            if (m->count % 64 == 0)
                m->cues = resize(m->cues, ((size_t)m->count + 64) * sizeof *m->cues);
            m->cues[m->count++] = (Cue){ms, m->position - m->segment};
        }
        m->cluster = m->position + master(&h, 0x1f43b675);
        m->cluster_time = ms;
        field_uint(&h, 0xe7, ms);
    }
    tag(&h, 0xa3, length0 + 4);
    be(&h, 0x81, 1);
    be(&h, ms - m->cluster_time, 2);
    be(&h, key ? 0x80 : 0, 1);
    if (!emit(m, &h) || !write_bytes(m, data, length0))
        return false;
    m->outputs++;
    return true;
}
static bool finish_file(WebM *m) {
    if (!m->outputs || m->outputs != m->inputs || !close_cluster(m))
        return false;
    Header h = {0};
    DWORD cues_at = m->position - m->segment;
    DWORD start = m->position + master(&h, 0x1c53bb6b);
    if (!emit(m, &h))
        return false;
    for (int i = 0; i < m->count; i++) {
        h.n = 0;
        DWORD point0 = master(&h, 0xbb);
        field_uint(&h, 0xb3, m->cues[i].time);
        DWORD pos = master(&h, 0xb7);
        field_uint(&h, 0xf7, 1);
        field_uint(&h, 0xf1, m->cues[i].position);
        close_master(&h, pos);
        close_master(&h, point0);
        if (!emit(m, &h))
            return false;
    }
    double duration = 1000. * m->outputs / m->fps;
    uint64_t bits;
    memcpy(&bits, &duration, sizeof bits);
    return patch_be(m, start - 8, (1ull << 56) | (m->position - start), 8) &&
           patch_be(m, m->segment - 8, (1ull << 56) | (m->position - m->segment), 8) &&
           patch_be(m, m->duration, bits, 8) && patch_be(m, m->cues_position, cues_at, 4) &&
           SUCCEEDED(IMFByteStream_Flush(m->file));
}

/* Pull all pending samples before sending another frame. Finishing a clip also
   drains the encoder so that delayed pictures reach the file. */
static bool pull_frames(WebM *m) {
    for (;;) {
        MFT_OUTPUT_DATA_BUFFER out = {0};
        DWORD status0 = 0;
        IMFSample *owned = NULL;
        if (!(m->info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES))) {
            IMFMediaBuffer *buffer = NULL;
            if (!m->info.cbSize || m->info.cbSize > 64 * 1024 * 1024 ||
                FAILED(MFCreateAlignedMemoryBuffer(m->info.cbSize, m->info.cbAlignment, &buffer)))
                return false;
            bool ok = SUCCEEDED(MFCreateSample(&owned)) && SUCCEEDED(IMFSample_AddBuffer(owned, buffer));
            IMFMediaBuffer_Release(buffer);
            if (!ok) {
                if (owned)
                    IMFSample_Release(owned);
                return false;
            }
            out.pSample = owned;
        }
        HRESULT hr = IMFTransform_ProcessOutput(m->encoder, 0, 1, &out, &status0);
        if (out.pEvents)
            IMFCollection_Release(out.pEvents);
        bool ok = false;
        if (SUCCEEDED(hr) && out.pSample) {
            IMFMediaBuffer *data = NULL;
            if (SUCCEEDED(IMFSample_ConvertToContiguousBuffer(out.pSample, &data))) {
                BYTE *bytes = NULL;
                DWORD size0 = 0;
                if (SUCCEEDED(IMFMediaBuffer_Lock(data, &bytes, NULL, &size0))) {
                    ok = webm_block(m, bytes, size0);
                    IMFMediaBuffer_Unlock(data);
                }
                IMFMediaBuffer_Release(data);
            }
        }
        if (owned)
            IMFSample_Release(owned);
        if (out.pSample && out.pSample != owned)
            IMFSample_Release(out.pSample);
        if (hr == MF_E_TRANSFORM_NEED_MORE_INPUT)
            return true;
        if (!ok)
            return false;
    }
}
WebM *webm_begin(IMFByteStream *file, IMFMediaType *in, IMFMediaType *out, int w, int h, int fps) {
    if (!file || !in || !out || fps <= 0)
        return NULL;
    WebM *m = calloc(1, sizeof *m);
    if (!m)
        return NULL;
    m->file = file;
    m->fps = fps;
    m->encoder = vp9_encoder(in, out);
    if (!m->encoder || FAILED(IMFTransform_GetOutputStreamInfo(m->encoder, 0, &m->info)) ||
        FAILED(IMFTransform_ProcessMessage(m->encoder, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)) ||
        FAILED(IMFTransform_ProcessMessage(m->encoder, MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)) ||
        !start_file(m, w, h)) {
        webm_end(m, false);
        return NULL;
    }
    return m;
}
bool webm_push(WebM *m, IMFSample *sample) {
    if (!m || !sample || m->inputs >= 18000)
        return false;
    HRESULT hr = IMFTransform_ProcessInput(m->encoder, 0, sample, 0);
    if (hr == MF_E_NOTACCEPTING && pull_frames(m))
        hr = IMFTransform_ProcessInput(m->encoder, 0, sample, 0);
    if (FAILED(hr))
        return false;
    m->inputs++;
    return pull_frames(m);
}
bool webm_end(WebM *m, bool save) {
    if (!m)
        return false;
    bool ok = false;
    if (m->encoder) {
        if (save && m->inputs > 0) {
            IMFTransform_ProcessMessage(m->encoder, MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            ok = SUCCEEDED(IMFTransform_ProcessMessage(m->encoder, MFT_MESSAGE_COMMAND_DRAIN, 0)) &&
                 pull_frames(m) && finish_file(m);
        }
        if (!ok)
            IMFTransform_ProcessMessage(m->encoder, MFT_MESSAGE_COMMAND_FLUSH, 0);
        IMFTransform_ProcessMessage(m->encoder, MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        IMFTransform_Release(m->encoder);
    }
    free(m->cues);
    free(m);
    return ok;
}
