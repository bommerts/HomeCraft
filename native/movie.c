#define COBJMACROS
#include "desktop.h"
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>

/* The sink owns only the temporary stream. Publish after the MP4 index is complete. */
struct Movie {
    wchar_t path[32768];
    wchar_t temp[32768];
    IMFSinkWriter *writer;
    WebM *webm;
    IMFByteStream *stream;
    DWORD track;
    int width, height, fps, frame;
    bool startup, com, created;
};
static bool media_format(IMFMediaType *type, Movie *m, const GUID *codec) {
    return SUCCEEDED(IMFMediaType_SetGUID(type, &MF_MT_MAJOR_TYPE, &MFMediaType_Video)) &&
           SUCCEEDED(IMFMediaType_SetGUID(type, &MF_MT_SUBTYPE, codec)) &&
           SUCCEEDED(IMFMediaType_SetUINT32(type, &MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive)) &&
           SUCCEEDED(
               IMFMediaType_SetUINT64(type, &MF_MT_FRAME_SIZE, ((UINT64)m->width << 32) | (UINT32)m->height)) &&
           SUCCEEDED(IMFMediaType_SetUINT64(type, &MF_MT_FRAME_RATE, ((UINT64)m->fps << 32) | 1)) &&
           SUCCEEDED(IMFMediaType_SetUINT64(type, &MF_MT_PIXEL_ASPECT_RATIO, 0x100000001ULL));
}
uint32_t video_bitrate(int w, int h, int fps, const char *quality) {
    const char *key = quality ? quality : "";
    double bpp = SAME(key, "low") ? .04 : SAME(key, "medium") ? .07 : SAME(key, "max") ? .18 : .11;
    return (uint32_t)round(clamp((double)w * h * fps * bpp, 1000000, 80000000));
}
static bool webm_name(const wchar_t *name) {
    const wchar_t *ext = wcsrchr(name, L'.');
    return ext && !_wcsicmp(ext, L".webm");
}
Movie *movie_begin(const wchar_t *path, int width, int height, int fps, const char *quality) {
    if (!path || !*path || wcslen(path) > 32720 || width < 64 || height < 64 || width > 4096 || height > 4096 ||
        width * height > 4096 * 2304 || (width | height) & 1 || fps < 1 || fps > 60)
        return NULL;
    Movie *m = calloc(1, sizeof *m);
    if (!m)
        return NULL;
    if (!saving_name(path, m->temp)) {
        free(m);
        return NULL;
    }
    wcscpy(m->path, path);
    bool webm = webm_name(path);
    wcscat(m->temp, webm ? L".webm" : L".mp4");
    m->width = width;
    m->height = height;
    m->fps = fps;
    HRESULT init = CoInitializeEx(NULL, COINIT_MULTITHREADED);
    m->com = SUCCEEDED(init);
    m->startup = (m->com || init == RPC_E_CHANGED_MODE) && SUCCEEDED(MFStartup(MF_VERSION, MFSTARTUP_FULL));
    IMFMediaType *out = NULL, *in = NULL;
    m->created = m->startup && SUCCEEDED(MFCreateFile(MF_ACCESSMODE_READWRITE, MF_OPENMODE_FAIL_IF_EXIST,
                                                      MF_FILEFLAGS_NONE, m->temp, &m->stream));
    bool ok = m->created && SUCCEEDED(MFCreateMediaType(&out)) &&
              media_format(out, m, webm ? &MFVideoFormat_VP90 : &MFVideoFormat_H264) &&
              SUCCEEDED(IMFMediaType_SetUINT32(out, &MF_MT_AVG_BITRATE,
                                               video_bitrate(width, height, fps, quality))) &&
              SUCCEEDED(MFCreateMediaType(&in)) && media_format(in, m, &MFVideoFormat_NV12);
    if (ok && webm) {
        m->webm = webm_begin(m->stream, in, out, width, height, fps);
        ok = m->webm != NULL;
    } else if (ok)
        ok = SUCCEEDED(MFCreateSinkWriterFromURL(m->temp, m->stream, NULL, &m->writer)) &&
             SUCCEEDED(IMFSinkWriter_AddStream(m->writer, out, &m->track)) &&
             SUCCEEDED(IMFSinkWriter_SetInputMediaType(m->writer, m->track, in, NULL)) &&
             SUCCEEDED(IMFSinkWriter_BeginWriting(m->writer));
    if (in)
        IMFMediaType_Release(in);
    if (out)
        IMFMediaType_Release(out);
    if (!ok) {
        movie_end(m, false);
        return NULL;
    }
    return m;
}
/* Limited-range BT.601 with one averaged UV pair per 2x2 block. */
static void nv12(BYTE *dst, const uint32_t *src, int w, int h) {
    BYTE *uv = dst + w * h;
    for (int y = 0; y < h; y += 2)
        for (int x = 0; x < w; x += 2) {
            int rr = 0, gg = 0, bb = 0;
            for (int k = 0; k < 4; k++) {
                int i = (y + k / 2) * w + x + (k & 1);
                uint32_t p = src[i];
                int r = (p >> 16) & 255, g = (p >> 8) & 255, b = p & 255;
                dst[i] = (BYTE)(16 + ((66 * r + 129 * g + 25 * b + 128) >> 8));
                rr += r;
                gg += g;
                bb += b;
            }
            *uv++ = (BYTE)(128 + ((-38 * rr - 74 * gg + 112 * bb + 512) >> 10));
            *uv++ = (BYTE)(128 + ((112 * rr - 94 * gg - 18 * bb + 512) >> 10));
        }
}
bool movie_frame(Movie *m, const uint32_t *pixels) {
    if (!m || !pixels)
        return false;
    IMFMediaBuffer *buffer = NULL;
    IMFSample *sample = NULL;
    BYTE *dst = NULL;
    DWORD size = (DWORD)(m->width * m->height * 3 / 2);
    LONGLONG start = m->frame * 10000000LL / m->fps, end = (m->frame + 1) * 10000000LL / m->fps;
    QWORD bytes = 0;
    bool ok = m->frame < 18000 && SUCCEEDED(IMFByteStream_GetLength(m->stream, &bytes)) && bytes < MAX_VIDEO &&
              SUCCEEDED(MFCreateMemoryBuffer(size, &buffer)) &&
              SUCCEEDED(IMFMediaBuffer_Lock(buffer, &dst, NULL, NULL));
    if (ok) {
        nv12(dst, pixels, m->width, m->height);
        ok = SUCCEEDED(IMFMediaBuffer_Unlock(buffer)) &&
             SUCCEEDED(IMFMediaBuffer_SetCurrentLength(buffer, size)) && SUCCEEDED(MFCreateSample(&sample)) &&
             SUCCEEDED(IMFSample_AddBuffer(sample, buffer)) &&
             SUCCEEDED(IMFSample_SetSampleTime(sample, start)) &&
             SUCCEEDED(IMFSample_SetSampleDuration(sample, end - start)) &&
             (m->webm ? webm_push(m->webm, sample)
                      : SUCCEEDED(IMFSinkWriter_WriteSample(m->writer, m->track, sample)));
    }
    if (sample)
        IMFSample_Release(sample);
    if (buffer)
        IMFMediaBuffer_Release(buffer);
    if (ok)
        m->frame++;
    return ok;
}
bool movie_end(Movie *m, bool save) {
    if (!m)
        return false;
    bool ok = m->webm ? webm_end(m->webm, save)
                      : save && m->frame && m->writer && SUCCEEDED(IMFSinkWriter_Finalize(m->writer));
    if (m->writer)
        IMFSinkWriter_Release(m->writer);
    if (m->stream) {
        IMFByteStream_Close(m->stream);
        IMFByteStream_Release(m->stream);
    }
    if (m->startup)
        MFShutdown();
    if (m->com)
        CoUninitialize();
    if (m->created) {
        WIN32_FILE_ATTRIBUTE_DATA data;
        ok = ok && GetFileAttributesExW(m->temp, GetFileExInfoStandard, &data) && !data.nFileSizeHigh &&
             data.nFileSizeLow > 0 && data.nFileSizeLow <= MAX_VIDEO &&
             MoveFileExW(m->temp, m->path, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH);
        if (!ok)
            DeleteFileW(m->temp);
    }
    free(m);
    return ok;
}

/* One live session, with a single reusable readback and encoder buffer.
   The stream is finalized before the user's destination is replaced. */
typedef struct {
    Movie *movie;
    uint32_t *frame, *readback;
    size_t capacity;
    ULONGLONG start, paused_at;
    int frames, manual_frames, width, height, fps;
    bool paused, manual, failed, full;
} LiveVideo;
static LiveVideo recording;
bool recording_active(void) {
    return recording.movie != NULL;
}
bool recording_paused(void) {
    return recording.paused;
}
int recording_count(void) {
    return recording.frames;
}
static bool record_quality(const wchar_t *path, int width, int height, int fps, ULONGLONG now,
                           const char *quality) {
    if (recording_active() || !path || !*path)
        return false;
    Movie *m = movie_begin(path, width, height, fps, quality);
    if (!m)
        return false;
    recording = (LiveVideo){.movie = m, .width = width, .height = height, .fps = fps, .start = now};
    recording.frame = calloc((size_t)width * height, sizeof(uint32_t));
    if (!recording.frame || (app.main && !SetTimer(app.main, 4, (UINT)fmax(10, 1000 / fps), NULL))) {
        recording_end(false);
        return false;
    }
    return true;
}
bool recording_start(const wchar_t *path, int width, int height, int fps, ULONGLONG now) {
    return record_quality(path, width, height, fps, now, "high");
}
bool recording_end(bool save) {
    LiveVideo *r = &recording;
    if (!r->movie)
        return false;
    if (app.main)
        KillTimer(app.main, 4);
    Movie *m = r->movie;
    bool failed = r->failed;
    free(r->frame);
    free(r->readback);
    *r = (LiveVideo){0};
    return movie_end(m, save && !failed);
}
void recording_pause(ULONGLONG now) {
    LiveVideo *r = &recording;
    if (!r->movie)
        return;
    if (!r->paused)
        r->paused_at = now;
    else if (now >= r->paused_at)
        r->start += now - r->paused_at;
    r->paused = !r->paused;
}
static int frames_due(ULONGLONG now) {
    LiveVideo *r = &recording;
    if (!r->movie || r->full || r->failed)
        return 0;
    if (r->paused)
        return r->manual ? 1 : 0;
    ULONGLONG elapsed = now > r->start ? now - r->start : 0;
    int timed = elapsed >= 300000 ? 300 * r->fps : (int)(elapsed * r->fps / 1000) + 1;
    int target = (int)fmin(timed + r->manual_frames + (r->manual ? 1 : 0), 300 * r->fps);
    return (int)clamp(target - r->frames, 0, r->fps);
}
bool recording_frame(const uint32_t *data, int width, int height, bool gl_order, ULONGLONG now) {
    LiveVideo *r = &recording;
    if (!r->movie || !data || width <= 0 || height <= 0 || width > 16384 || height > 16384)
        return false;
    int pending = frames_due(now);
    if (!pending)
        return !r->failed;
    if (r->manual) {
        /* Count inserted frames directly. Rounded millisecond offsets drift at 24, 30 and 60 fps. */
        r->manual = false;
        r->manual_frames++;
    }
    double scale = fmin((double)r->width / width, (double)r->height / height);
    int w = (int)fmax(1, round(width * scale)), h = (int)fmax(1, round(height * scale));
    int x0 = (r->width - w) / 2, y0 = (r->height - h) / 2;
    if (w != r->width || h != r->height)
        memset(r->frame, 0, (size_t)r->width * r->height * sizeof(uint32_t));
    for (int y = 0; y < h; y++) {
        int sy = (int)((y + .5) * height / h);
        const uint32_t *src = data + (size_t)(gl_order ? height - sy - 1 : sy) * width;
        uint32_t *dst = r->frame + (size_t)(y0 + y) * r->width + x0;
        for (int x = 0; x < w; x++) {
            uint32_t c = src[(int)((x + .5) * width / w)];
            dst[x] = gl_order ? ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255) : c;
        }
    }
    while (pending-- > 0 && !r->full) {
        if (!movie_frame(r->movie, r->frame)) {
            r->failed = true;
            return false;
        }
        r->frames++;
        r->full = r->frames >= 300 * r->fps;
        if (!r->full && r->frames % r->fps == 0) {
            QWORD bytes = 0;
            if (SUCCEEDED(IMFByteStream_GetLength(r->movie->stream, &bytes)) &&
                bytes >= MAX_VIDEO - 24 * 1024 * 1024)
                r->full = true;
        }
    }
    return true;
}
void recording_draw(void) {
    LiveVideo *r = &recording;
    ULONGLONG now = GetTickCount64();
    if (!frames_due(now) || app.width <= 0 || app.height <= 0)
        return;
    size_t n = (size_t)app.width * app.height;
    if (n > 16777216) {
        r->failed = true;
        return;
    }
    if (r->capacity < n) {
        r->readback = resize(r->readback, n * sizeof(uint32_t));
        r->capacity = n;
    }
    glReadPixels(0, 0, app.width, app.height, GL_RGBA, GL_UNSIGNED_BYTE, r->readback);
    if (glGetError() != GL_NO_ERROR || !recording_frame(r->readback, app.width, app.height, true, now))
        r->failed = true;
}
void recording_finish(void) {
    if (!recording_active())
        return;
    bool full = recording.full;
    if (!recording_end(true))
        notice(L"Windows could not finish the recording. The destination was left unchanged.");
    else if (full)
        notice(L"The recording reached its time or size limit and was saved.");
    update_ui();
}
void recording_clock(ULONGLONG now) {
    if (!recording_active())
        return;
    if (recording.failed || recording.full) {
        recording_finish();
        return;
    }
    if (frames_due(now))
        redraw();
    if (app.status) {
        wchar_t text0[96];
        int seconds = recording.frames / recording.fps;
        swprintf(text0, COUNT(text0), L"  %ls   %02d:%02d    %d frames",
                 recording.paused ? L"Recording paused" : L"Recording", seconds / 60, seconds % 60,
                 recording.frames);
        SetWindowTextW(app.status, text0);
    }
}
bool video_dimensions(Json *opt, int view_width, int view_height) {
    int w = 1920, h = 1080;
    if (!opt || opt->kind != OBJECT)
        return false;
    if (is(opt, "size", "view")) {
        w = (int)fmax(64, view_width / 2 * 2);
        h = (int)fmax(64, view_height / 2 * 2);
    } else if (is(opt, "size", "720p")) {
        w = 1280;
        h = 720;
    } else if (is(opt, "size", "2160p")) {
        w = 3840;
        h = 2160;
    } else if (is(opt, "size", "custom")) {
        double x = num(opt, "width"), y = num(opt, "height");
        if (x < 64 || y < 64 || x > 4096 || y > 4096 || x != floor(x) || y != floor(y))
            return false;
        w = (int)x;
        h = (int)y;
    } else if (!is(opt, "size", "1080p") && *text(opt, "size"))
        return false;
    if (w > 4096 || h > 4096 || w * h > 4096 * 2304 || ((w | h) & 1))
        return false;
    setnum(opt, "width", w);
    setnum(opt, "height", h);
    return true;
}
void video_filename(wchar_t name[32768], const char *title, bool webm) {
    media_filename(name, title, webm ? L".webm" : L".mp4");
}
bool video_path(wchar_t path[32768], Json *opt, const char *title) {
    bool webm = is(opt, "format", "webm");
    video_filename(path, title, webm);
    return select_file(path, true, webm ? L"webm" : L"mp4",
                       webm ? L"VP9 video (*.webm)\0*.webm\0" : L"H.264 video (*.mp4)\0*.mp4\0");
}
static bool valid_custom(double n) {
    return n >= 64 && n <= 4096 && n == floor(n) && !((int)n & 1);
}
static void video_defaults(Json *opt, bool vp9) {
    Json *saved = get(app.prefs, "video");
    const char *size = text(saved, "size"), *quality = text(saved, "quality");
    if (!SAME(size, "view") && !SAME(size, "720p") && !SAME(size, "2160p") && !SAME(size, "custom"))
        size = "1080p";
    if (!SAME(quality, "low") && !SAME(quality, "medium") && !SAME(quality, "max"))
        quality = "high";
    double fps = num(saved, "fps"), width = num(saved, "width"), height = num(saved, "height");
    if (!valid_custom(width) || !valid_custom(height) || width * height > 4096 * 2304) {
        width = 1920;
        height = 1080;
    }
    setstr(opt, "size", size);
    setstr(opt, "quality", quality);
    setstr(opt, "format", vp9 && is(saved, "format", "webm") ? "webm" : "mp4");
    setnum(opt, "width", width);
    setnum(opt, "height", height);
    setnum(opt, "fps", fps >= 1 && fps <= 60 && floor(fps) == fps ? fps : 30);
    setnum(opt, "duration", 10);
}
bool video_options(Json *opt, int cmd) {
    bool vp9 = webm_available();
    video_defaults(opt, vp9);
    Setting fields[12] = {{L"Video", "size", L"Frame size", CHOICE, 0, 0, 0,
                           "view=Same as 3D view|720p=HD 1280 x 720|1080p=Full HD 1920 x 1080|2160p=4K UHD "
                           "3840 x 2160|custom=Custom size"},
                          {L"Video", "fps", L"Frames per second", INTEGER, 30, 1, 60},
                          {L"Video", "quality", L"Quality", CHOICE, 0, 0, 0,
                           "low=Low (small file)|medium=Medium|high=High|max=Maximum"},
                          {L"Video", "format", L"Format", vp9 ? CHOICE : READ_FIELD, 0, 0, 0,
                           vp9 ? "mp4=MP4 (H.264)|webm=WebM (VP9)" : "MP4 (H.264)"},
                          {L"Video", "_limit", L"Recording limit", READ_FIELD, 0, 0, 0, "5 minutes or 512 MB"}};
    int n = 5;
    if (cmd == ORBIT_FILE)
        fields[n++] = (Setting){L"Video", "duration", L"Duration (seconds)", REAL_VALUE, 10, .1, 300};
    if (cmd != WALK_RECORD)
        fields[n++] = (Setting){L"Video", "exposure", L"Exposure", REAL_VALUE, 0, -10, 10};
    fields[n++] = (Setting){
        L"Custom size", "_help", L"Frame size", READ_FIELD, 0, 0, 0, "Choose Custom size on the Video page"};
    fields[n++] = (Setting){L"Custom size", "width", L"Width in pixels (even)", INTEGER, 1920, 64, 4096};
    fields[n++] = (Setting){L"Custom size", "height", L"Height in pixels (even)", INTEGER, 1080, 64, 4096};
    Inspector ui = {cmd == ORBIT_FILE ? L"Orbit Video" : L"Record Walkthrough", opt, fields, n};
    double width, height;
    for (;;) {
        if (!inspect_settings(&ui))
            return false;
        width = num(opt, "width");
        height = num(opt, "height");
        if (video_dimensions(opt, app.width, app.height))
            break;
        notice(L"Use even dimensions from 64 to 4,096 pixels and at most 9,437,184 pixels per frame.");
        ui.initial_page = is(opt, "size", "custom") ? L"Custom size" : L"Video";
    }
    if (app.prefs) {
        Json *saved = put(app.prefs, "video", node(OBJECT));
        setstr(saved, "size", text(opt, "size"));
        setstr(saved, "quality", text(opt, "quality"));
        setstr(saved, "format", text(opt, "format"));
        setnum(saved, "fps", num(opt, "fps"));
        setnum(saved, "width", width);
        setnum(saved, "height", height);
        preferences_save();
    }
    return true;
}
void video_title(char *title, int capacity, bool orbit) {
    const wchar_t *base = wcsrchr(app.path, L'\\');
    wchar_t name[300];
    swprintf(name, COUNT(name), L"%.240ls", base ? base + 1 : app.path);
    wchar_t *ext = wcsrchr(name, L'.');
    if (ext)
        *ext = 0;
    if (!*name)
        wcscpy(name, L"House");
    wcscat(name, orbit ? L" orbit" : L" walkthrough");
    if (!WideCharToMultiByte(CP_UTF8, 0, name, -1, title, capacity, NULL, NULL))
        title[0] = 0;
}
bool record_command(int cmd) {
    if (cmd == WALK_RECORD) {
        if (recording_active())
            return true;
        Json *opts = node(OBJECT);
        wchar_t *path = file_buffer();
        char name[1024];
        video_title(name, COUNT(name), false);
        if (video_options(opts, cmd) && video_path(path, opts, name)) {
            if (app.view == PLAN_VIEW)
                show_view(ORBIT_VIEW);
            if (!record_quality(path, (int)num(opts, "width"), (int)num(opts, "height"), (int)num(opts, "fps"),
                                GetTickCount64(), text(opts, "quality")))
                notice(L"Could not start recording. Check the file location and the selected Windows video "
                       L"encoder.");
            update_ui();
            redraw();
        }
        free(path);
        drop(opts);
        return true;
    }
    if (!recording_active())
        return true;
    if (cmd == WALK_PAUSE)
        recording_pause(GetTickCount64());
    if (cmd == WALK_FRAME && recording.paused) {
        recording.manual = true;
        if (app.gl)
            RedrawWindow(app.gl, NULL, NULL, RDW_INVALIDATE | RDW_UPDATENOW);
    }
    if (cmd == WALK_STOP_RECORD)
        recording_finish();
    update_ui();
    redraw();
    return true;
}
