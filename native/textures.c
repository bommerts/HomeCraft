#define COBJMACROS
#include "layout.h"
#include <wincrypt.h>
#include <wincodec.h>
#include <shlwapi.h>

const wchar_t *picture_filter(void) {
    return L"Images (*.png, *.jpg, *.gif, *.bmp, *.tif, "
           L"*.webp, *.svg)\0*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.tif;*.tiff;*.webp;*.svg\0All files\0*.*\0";
}
static bool image_quality(IPropertyBag2 *bag, double quality) {
    if (!bag)
        return false;
    PROPBAG2 key = {.pstrName = L"ImageQuality"};
    VARIANT value = {0};
    V_VT(&value) = VT_R4;
    V_R4(&value) = (float)(quality * .01);
    return SUCCEEDED(IPropertyBag2_Write(bag, 1, &key, &value));
}
/* Plans may be 16000 pixels on a side. Feed the Windows encoder bounded
   strips, so it never needs a second bitmap the size of the drawing. */
static bool encode_wic(IWICImagingFactory *factory, IStream *stream, BYTE *pixels, int w, int h, bool alpha,
                       Json *options, PixelRows read_rows, void *source) {
    bool jpeg = is(options, "format", "jpg");
    IPropertyBag2 *bag = NULL;
    double dpi = is(options, "size", "inches") ? clamp(number(options, "dpi", 300), 36, 1200) : 96;
    IWICBitmapEncoder *encoder = NULL;
    IWICBitmapFrameEncode *frame0 = NULL;
    const GUID *requested = alpha ? &GUID_WICPixelFormat32bppBGRA : &GUID_WICPixelFormat24bppBGR;
    WICPixelFormatGUID fmt = *requested;
    bool ok = SUCCEEDED(IWICImagingFactory_CreateEncoder(
                  factory, jpeg ? &GUID_ContainerFormatJpeg : &GUID_ContainerFormatPng, NULL, &encoder)) &&
              SUCCEEDED(IWICBitmapEncoder_Initialize(encoder, stream, WICBitmapEncoderNoCache)) &&
              SUCCEEDED(IWICBitmapEncoder_CreateNewFrame(encoder, &frame0, jpeg ? &bag : NULL)) &&
              (!jpeg || image_quality(bag, clamp(number(options, "quality", 92), 10, 100))) &&
              SUCCEEDED(IWICBitmapFrameEncode_Initialize(frame0, bag)) &&
              SUCCEEDED(IWICBitmapFrameEncode_SetSize(frame0, (UINT)w, (UINT)h)) &&
              SUCCEEDED(IWICBitmapFrameEncode_SetResolution(frame0, dpi, dpi)) &&
              SUCCEEDED(IWICBitmapFrameEncode_SetPixelFormat(frame0, &fmt)) && IsEqualGUID(requested, &fmt);
    int lines = image_strip(w, h);
    BYTE *packed = !alpha && ok ? malloc((size_t)w * lines * 3) : NULL;
    if (!alpha && !packed)
        ok = false;
    for (int y = 0; y < h && ok; y += lines) {
        int rows = h - y < lines ? h - y : lines;
        if (alpha) {
            ok = SUCCEEDED(IWICBitmapFrameEncode_WritePixels(frame0, rows, 4 * w, 4 * w * rows,
                                                             pixels + (size_t)y * w * 4));
        } else {
            const BYTE *src = read_rows ? read_rows(source, y, rows) : pixels + (size_t)y * w * 4;
            if (!src) {
                ok = false;
                break;
            }
            for (int i = 0; i < w * rows; i++)
                memcpy(packed + i * 3, src + i * 4, 3);
            ok = SUCCEEDED(IWICBitmapFrameEncode_WritePixels(frame0, rows, 3 * w, 3 * w * rows, packed));
        }
    }
    free(packed);
    ok = ok && SUCCEEDED(IWICBitmapFrameEncode_Commit(frame0)) && SUCCEEDED(IWICBitmapEncoder_Commit(encoder));
    if (bag)
        IPropertyBag2_Release(bag);
    if (frame0)
        IWICBitmapFrameEncode_Release(frame0);
    if (encoder)
        IWICBitmapEncoder_Release(encoder);
    return ok;
}
static IStream *image_stream(IWICImagingFactory *factory, BYTE *pixels, UINT w, UINT h, bool alpha,
                             Json *options) {
    IStream *stream = NULL;
    if (!pixels || !w || !h || w > 16384 || h > 16384 || FAILED(CreateStreamOnHGlobal(NULL, TRUE, &stream)))
        return NULL;
    if (!encode_wic(factory, stream, pixels, (int)w, (int)h, alpha, options, NULL, NULL)) {
        IStream_Release(stream);
        return NULL;
    }
    return stream;
}
bool save_image_rows(const wchar_t *path, int w, int h, Json *options, PixelRows read_rows, void *source,
                     const volatile LONG *cancel) {
    if (!read_rows || w < 1 || h < 1 || w > 16384 || h > 16384)
        return false;
    if (is(options, "format", "webp")) {
        FileOutput output;
        FILE *f = begin_output(&output, path);
        int quality = (int)clamp(number(options, "quality", 92), 10, 100);
        return f && end_output(&output, webp_rows(f, w, h, quality, read_rows, source) && !(cancel && *cancel));
    }
    if (*text(options, "format") && !is(options, "format", "png") && !is(options, "format", "jpg"))
        return false;
    wchar_t *temp = file_buffer();
    if (!saving_name(path, temp)) {
        free(temp);
        return false;
    }
    HRESULT init = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    IWICImagingFactory *factory = NULL;
    IStream *out = NULL;
    bool ok = SUCCEEDED(CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                                         &IID_IWICImagingFactory, (void **)&factory)) &&
              SUCCEEDED(SHCreateStreamOnFileEx(temp, STGM_WRITE | STGM_SHARE_EXCLUSIVE | STGM_FAILIFTHERE,
                                               FILE_ATTRIBUTE_NORMAL, TRUE, NULL, &out));
    if (out) {
        ok = ok && encode_wic(factory, out, NULL, w, h, false, options, read_rows, source) &&
             SUCCEEDED(IStream_Commit(out, STGC_DEFAULT));
        IStream_Release(out);
        ok = ok && !(cancel && *cancel) &&
             MoveFileExW(temp, path, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH);
        if (!ok)
            DeleteFileW(temp);
    }
    free(temp);
    if (factory)
        IWICImagingFactory_Release(factory);
    if (SUCCEEDED(init))
        CoUninitialize();
    return ok;
}
IStream *bitmap_png(IWICImagingFactory *factory, BYTE *pixels, UINT w, UINT h, bool alpha) {
    return image_stream(factory, pixels, w, h, alpha, NULL);
}

static bool read_bitmap(IWICImagingFactory *factory, IWICBitmapDecoder *decoder, int limit, uint32_t **pixels,
                        int *width, int *height) {
    IWICBitmapFrameDecode *frame0 = NULL;
    IWICFormatConverter *converter = NULL;
    IWICBitmapScaler *scale = NULL;
    UINT w = 0, h = 0;
    *pixels = NULL;
    *width = *height = 0;
    bool ok = limit > 0 && limit <= 4096 && SUCCEEDED(IWICBitmapDecoder_GetFrame(decoder, 0, &frame0)) &&
              SUCCEEDED(IWICBitmapFrameDecode_GetSize(frame0, &w, &h)) && w > 0 && h > 0 && w <= 32768 &&
              h <= 32768 && (uint64_t)w * h <= 100000000;
    IWICBitmapSource *src = (IWICBitmapSource *)frame0;
    if (ok && (w > (UINT)limit || h > (UINT)limit)) {
        double ratio = limit / fmax(w, h);
        w = (UINT)fmax(1, round(w * ratio));
        h = (UINT)fmax(1, round(h * ratio));
        ok = SUCCEEDED(IWICImagingFactory_CreateBitmapScaler(factory, &scale)) &&
             SUCCEEDED(IWICBitmapScaler_Initialize(scale, src, w, h, WICBitmapInterpolationModeFant));
        src = (IWICBitmapSource *)scale;
    }
    if (ok)
        ok = SUCCEEDED(IWICImagingFactory_CreateFormatConverter(factory, &converter)) &&
             SUCCEEDED(IWICFormatConverter_Initialize(converter, src, &GUID_WICPixelFormat32bppBGRA,
                                                      WICBitmapDitherTypeNone, NULL, 0,
                                                      WICBitmapPaletteTypeCustom));
    if (ok) {
        UINT stride = w * 4;
        uint32_t *data = resize(NULL, (size_t)stride * h);
        ok = SUCCEEDED(IWICFormatConverter_CopyPixels(converter, NULL, stride, stride * h, (BYTE *)data));
        if (ok) {
            *width = (int)w;
            *height = (int)h;
            *pixels = data;
        } else
            free(data);
    }
    if (converter)
        IWICFormatConverter_Release(converter);
    if (scale)
        IWICBitmapScaler_Release(scale);
    if (frame0)
        IWICBitmapFrameDecode_Release(frame0);
    return ok;
}
static bool embed_bytes(Json *picture, const BYTE *data, DWORD bytes, const char *prefix) {
    if (!picture || !data || !bytes || bytes > 12u * 1024 * 1024)
        return false;
    DWORD cap = 0, flags = CRYPT_STRING_BASE64 | CRYPT_STRING_NOCRLF;
    if (!CryptBinaryToStringA(data, bytes, flags, NULL, &cap))
        return false;
    size_t n = strlen(prefix);
    char *url = resize(NULL, n + cap);
    memcpy(url, prefix, n);
    bool ok = CryptBinaryToStringA(data, bytes, flags, url + n, &cap) != 0;
    if (ok)
        setstr(picture, "dataUrl", url);
    free(url);
    return ok;
}
bool set_picture_bytes(Json *picture, const BYTE *data, DWORD bytes, bool jpeg) {
    return bytes <= 8u * 1024 * 1024 &&
           embed_bytes(picture, data, bytes, jpeg ? "data:image/jpeg;base64," : "data:image/png;base64,");
}
static bool embed_picture(Json *picture, IStream *stream, bool jpeg) {
    if (!stream)
        return false;
    HGLOBAL mem = NULL;
    STATSTG stat = {0};
    bool ok = SUCCEEDED(IStream_Stat(stream, &stat, STATFLAG_NONAME)) && stat.cbSize.QuadPart > 0 &&
              stat.cbSize.QuadPart <= 6 * 1024 * 1024 && SUCCEEDED(GetHGlobalFromStream(stream, &mem));
    BYTE *data = ok ? GlobalLock(mem) : NULL;
    if (data) {
        ok = set_picture_bytes(picture, data, stat.cbSize.LowPart, jpeg);
        GlobalUnlock(mem);
    } else
        ok = false;
    IStream_Release(stream);
    return ok;
}
bool picture_jpeg(Json *picture, BYTE *pixels, int w, int h) {
    if (!picture || !pixels || w < 1 || h < 1 || w > 4096 || h > 4096)
        return false;
    HRESULT init = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    IWICImagingFactory *factory = NULL;
    Json *options = node(OBJECT);
    setstr(options, "format", "jpg");
    setnum(options, "quality", 88);
    bool ok = SUCCEEDED(CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                                         &IID_IWICImagingFactory, (void **)&factory)) &&
              embed_picture(picture, image_stream(factory, pixels, w, h, false, options), true);
    drop(options);
    if (factory)
        IWICImagingFactory_Release(factory);
    if (SUCCEEDED(init))
        CoUninitialize();
    return ok;
}
bool import_picture(const wchar_t *path, Json *picture, int limit, uint32_t *average) {
    WIN32_FILE_ATTRIBUTE_DATA info;
    if (!GetFileAttributesExW(path, GetFileExInfoStandard, &info) || info.nFileSizeHigh ||
        info.nFileSizeLow > 64u * 1024u * 1024u)
        return false;
    HRESULT init = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    IWICImagingFactory *factory = NULL;
    IWICBitmapDecoder *decoder = NULL;
    uint32_t *pixels = NULL;
    int w = 0, h = 0;
    bool ok = SUCCEEDED(CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                                         &IID_IWICImagingFactory, (void **)&factory));
    const wchar_t *extension = wcsrchr(path, L'.');
    if (ok && extension && !_wcsicmp(extension, L".svg"))
        ok = svg_picture(factory, path, limit, &pixels, &w, &h);
    else if (ok)
        ok = SUCCEEDED(IWICImagingFactory_CreateDecoderFromFilename(
                 factory, path, NULL, GENERIC_READ, WICDecodeMetadataCacheOnDemand, &decoder)) &&
             read_bitmap(factory, decoder, limit, &pixels, &w, &h);
    if (ok)
        ok = embed_picture(picture, bitmap_png(factory, (BYTE *)pixels, w, h, true), false);
    if (ok) {
        const wchar_t *name = wcsrchr(path, L'\\');
        char label[1024] = {0};
        if (WideCharToMultiByte(CP_UTF8, 0, name ? name + 1 : path, -1, label, sizeof label, NULL, NULL) <= 0)
            strcpy(label, "Imported image");
        setstr(picture, "name", label);
        setnum(picture, "width", w);
        setnum(picture, "height", h);
        if (average) {
            uint64_t red = 0, green = 0, blue = 0, total = 0;
            for (int i = 0; i < w * h; i++) {
                uint32_t c = pixels[i], a = c >> 24;
                total += a;
                red += a * ((c >> 16) & 255);
                green += a * ((c >> 8) & 255);
                blue += a * (c & 255);
            }
            *average =
                total ? (uint32_t)(((red / total) << 16) | ((green / total) << 8) | (blue / total)) : 0xffffff;
        }
    }
    free(pixels);
    if (decoder)
        IWICBitmapDecoder_Release(decoder);
    if (factory)
        IWICImagingFactory_Release(factory);
    if (SUCCEEDED(init))
        CoUninitialize();
    return ok;
}
bool decode_picture(Json *picture, int limit, uint32_t **pixels, int *width, int *height) {
    *pixels = NULL;
    *width = *height = 0;
    const char *url = text(picture, "dataUrl"), *key = strstr(url, ";base64,");
    if (!key || strncmp(url, "data:image/", 11) || key - url > 72)
        return false;
    const char *src = key + 8;
    size_t len = strlen(src);
    DWORD bytes = 0;
    if (!len || len > 16u * 1024u * 1024u ||
        !CryptStringToBinaryA(src, (DWORD)len, CRYPT_STRING_BASE64, NULL, &bytes, NULL, NULL) || !bytes)
        return false;
    BYTE *raw = resize(NULL, bytes);
    HRESULT init = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    IWICImagingFactory *factory = NULL;
    IWICBitmapDecoder *decoder = NULL;
    IWICStream *stream = NULL;
    bool ok = CryptStringToBinaryA(src, (DWORD)len, CRYPT_STRING_BASE64, raw, &bytes, NULL, NULL) &&
              SUCCEEDED(CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                                         &IID_IWICImagingFactory, (void **)&factory)) &&
              SUCCEEDED(IWICImagingFactory_CreateStream(factory, &stream)) &&
              SUCCEEDED(IWICStream_InitializeFromMemory(stream, raw, bytes)) &&
              SUCCEEDED(IWICImagingFactory_CreateDecoderFromStream(factory, (IStream *)stream, NULL,
                                                                   WICDecodeMetadataCacheOnDemand, &decoder)) &&
              read_bitmap(factory, decoder, limit, pixels, width, height);
    if (decoder)
        IWICBitmapDecoder_Release(decoder);
    if (stream)
        IWICStream_Release(stream);
    if (factory)
        IWICImagingFactory_Release(factory);
    if (SUCCEEDED(init))
        CoUninitialize();
    free(raw);
    return ok;
}

/* The plan and sheet painters share this UI-thread cache. Keeping the transform
   in the pixels lets printed EMF and PDF output use the same alpha bitmap. */
typedef struct {
    uint64_t key, age;
    V u, v;
    bool mono;
    int width, height;
    HBITMAP bitmap;
} PictureTile;
enum { TILE_BYTES = 32 * 1024 * 1024 };
static PictureTile tiles[32];
static uint64_t picture_age;
static size_t tile_total;
static void release_tile(PictureTile *tile) {
    if (tile->bitmap)
        DeleteObject(tile->bitmap);
    tile_total -= (size_t)tile->width * tile->height * 4;
    *tile = (PictureTile){0};
}
void clear_plan_pictures(void) {
    for (int i = 0; i < COUNT(tiles); i++)
        release_tile(tiles + i);
    picture_age = 0;
}
static PictureTile *tile_slot(size_t bytes) {
    for (;;) {
        PictureTile *empty = NULL, *oldest = NULL;
        for (int i = 0; i < COUNT(tiles); i++) {
            PictureTile *t = tiles + i;
            if (!t->age)
                empty = t;
            else if (!oldest || t->age < oldest->age)
                oldest = t;
        }
        if (empty && bytes + tile_total <= TILE_BYTES)
            return empty;
        if (!oldest)
            return NULL;
        release_tile(oldest);
    }
}
static void picture_color(BYTE *dst, const BYTE *source, int w, int h, double x, double y, bool mono) {
    if (x < 0 || x >= 1 || y < 0 || y >= 1) {
        memset(dst, 0, 4);
        return;
    }
    x = clamp(x * w - .5, 0, w - 1);
    y = clamp(y * h - .5, 0, h - 1);
    int ix = (int)x, iy = (int)y;
    int dx = ix + 1 < w ? 4 : 0, dy = iy + 1 < h ? w * 4 : 0;
    const BYTE *p = source + 4 * (iy * w + ix);
    x -= ix;
    y -= iy;
    for (int k = 0; k < 4; k++, p++) {
        double top = p[0] + x * (p[dx] - p[0]), bottom = p[dy] + x * (p[dy + dx] - p[dy]);
        dst[k] = (BYTE)(top + y * (bottom - top) + .5);
    }
    if (mono)
        dst[0] = dst[1] = dst[2] = (BYTE)((29 * dst[0] + 150 * dst[1] + 77 * dst[2] + 128) >> 8);
}
static PictureTile *picture_tile(Json *picture, V u, V axis, bool mono) {
    uint64_t key = json_stamp(0, get(picture, "dataUrl"));
    for (int i = 0; i < COUNT(tiles); i++) {
        PictureTile *t = tiles + i;
        if (t->age && t->key == key && t->mono == mono && dist(u, t->u) < 1e-8 && dist(axis, t->v) < 1e-8) {
            t->age = ++picture_age;
            return t;
        }
    }
    uint32_t *pixels = NULL;
    int w, h;
    if (!decode_picture(picture, 2048, &pixels, &w, &h)) {
        PictureTile *bad = tile_slot(0);
        if (bad)
            *bad = (PictureTile){.key = key, .age = ++picture_age, .u = u, .v = axis, .mono = mono};
        return NULL;
    }
    double width = fabs(u.x) + fabs(axis.x), height = fabs(u.y) + fabs(axis.y);
    double density = fmin(2048 / fmax(width, height), fmax(w / length(u), h / length(axis)));
    int tw = (int)clamp(round(width * density), 1, 2048), th = (int)clamp(round(height * density), 1, 2048);
    size_t bytes = (size_t)tw * th * 4;
    PictureTile *tile = tile_slot(bytes);
    BITMAPINFO info = {0};
    info.bmiHeader = (BITMAPINFOHEADER){
        .biSize = sizeof(BITMAPINFOHEADER), .biWidth = tw, .biHeight = -th, .biPlanes = 1, .biBitCount = 32};
    void *dst = NULL;
    HBITMAP bitmap = tile ? CreateDIBSection(NULL, &info, DIB_RGB_COLORS, &dst, NULL, 0) : NULL;
    if (!bitmap) {
        free(pixels);
        return NULL;
    }
    BYTE *raw = (BYTE *)pixels;
    for (int i = 0; i < w * h; i++) {
        BYTE *p = raw + 4 * i;
        if (p[3] < 255)
            for (int j = 0; j < 3; j++)
                p[j] = (BYTE)((p[j] * p[3] + 127) / 255);
    }
    if (!mono && tw == w && th == h && u.x > 0 && axis.y > 0 && fabs(u.y) + fabs(axis.x) < 1e-12)
        memcpy(dst, pixels, bytes);
    else {
        double det = cross(u, axis);
        double x0 = fmin(u.x, 0) + fmin(axis.x, 0), y0 = fmin(u.y, 0) + fmin(axis.y, 0);
        for (int i = 0; i < th; i++) {
            V p = v(x0 + .5 * width / tw, y0 + (i + .5) * height / th);
            for (int j = 0; j < tw; j++, p.x += width / tw)
                picture_color((BYTE *)dst + 4 * (i * tw + j), raw, w, h, cross(p, axis) / det,
                              cross(u, p) / det, mono);
        }
    }
    free(pixels);
    tile_total += bytes;
    *tile = (PictureTile){key, ++picture_age, u, axis, mono, tw, th, bitmap};
    return tile;
}
bool draw_plan_picture(HDC dc, Json *picture, V a, V b, V d, bool mono) {
    if (!picture || !dc)
        return false;
    V u = sub(b, a), axis = sub(d, a);
    double span = fmax(length(u), length(axis));
    if (span < .01 || fabs(cross(u, axis)) < 1e-10 * span * span)
        return false;
    double x0 = a.x + fmin(0, u.x) + fmin(0, axis.x), y0 = a.y + fmin(0, u.y) + fmin(0, axis.y);
    double x1 = x0 + fabs(u.x) + fabs(axis.x), y1 = y0 + fabs(u.y) + fabs(axis.y);
    RECT rect = {(LONG)clamp(round(x0), -8000000, 8000000), (LONG)clamp(round(y0), -8000000, 8000000),
                 (LONG)clamp(round(x1), -8000000, 8000000), (LONG)clamp(round(y1), -8000000, 8000000)};
    if (rect.left == rect.right || rect.top == rect.bottom)
        return true;
    if (GetObjectType(dc) != OBJ_ENHMETADC && !RectVisible(dc, &rect))
        return true;
    PictureTile *tile = picture_tile(picture, mul(u, 1 / span), mul(axis, 1 / span), mono);
    if (!tile || !tile->bitmap)
        return false;
    HDC src = CreateCompatibleDC(NULL);
    HGDIOBJ old = src ? SelectObject(src, tile->bitmap) : NULL;
    bool ok =
        old && AlphaBlend(dc, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, src, 0, 0,
                          tile->width, tile->height, (BLENDFUNCTION){AC_SRC_OVER, 0, 255, AC_SRC_ALPHA});
    if (old)
        SelectObject(src, old);
    if (src)
        DeleteDC(src);
    return ok;
}

/* Texture coordinates are inches before rotation and repeat. A shared origin
   keeps the bond aligned where two pieces of the same wall meet. */
static double frac(double x) {
    return x - floor(x);
}
static double modulus(double x, double period) {
    return frac(x / period) * period;
}
static double distance_to_line(double x, double period) {
    return fabs(remainder(x, period));
}
static int texture_units(Json *params, const char *key, int fallback) {
    return (int)clamp(round(number(params, key, fallback)), 1, 1024);
}
static double component(Json *object, const char *key, int i, double fallback) {
    Json *x = at(get(object, key), i);
    return x && x->kind == NUMBER ? x->number : fallback;
}
Json *material_pattern(Json *m) {
    Json *explicit0 = get(m, "pattern");
    if (*text(explicit0, "type"))
        return copy(explicit0);
    Json *p = node(OBJECT), *par = get(m, "textureParams");
    double tw = component(m, "tile", 0, 48), th = component(m, "tile", 1, 48), w = 12, h = 12,
           turn = num(m, "angle");
    const char *key = text(m, "texture"), *type = "none";
    if (SAME(key, "brick")) {
        type = is(par, "bond", "stack") ? "grid" : "brick";
        w = tw / texture_units(par, "cols", 4);
        h = th / texture_units(par, "courses", 12);
    } else if (SAME(key, "subway") || (SAME(key, "pavers") && !is(par, "pattern", "herringbone"))) {
        type = "brick";
        w = tw / texture_units(par, "cols", 4);
        h = th / texture_units(par, "rows", 8);
    } else if (SAME(key, "tile-grid") || SAME(key, "checker")) {
        type = "tile";
        w = tw / texture_units(par, "cols", 2);
        h = th / texture_units(par, "rows", 2);
    } else if (SAME(key, "hex-tile") || SAME(key, "penny-tile")) {
        type = "tile";
        w = tw / 4;
        h = th / 4;
    } else if (SAME(key, "ashlar") || SAME(key, "ledgestone")) {
        bool ash = SAME(key, "ashlar");
        type = "grid-offset";
        h = th / texture_units(par, "courses", ash ? 6 : 20);
        w = h * (ash ? 2.2 : 7);
        setnum(p, "rowOffset", ash ? .5 : .37);
    } else if (SAME(key, "fieldstone")) {
        type = "stone";
        w = h = tw / texture_units(par, "cells", 6);
    } else if (SAME(key, "shingles") || SAME(key, "slate") || SAME(key, "cedar-shake")) {
        type = "shingles";
        h = th / texture_units(par, "rows", 8);
        w = tw / (SAME(key, "shingles") ? texture_units(par, "tabs", 3)
                  : SAME(key, "slate")  ? texture_units(par, "cols", 4)
                                        : 6);
    } else if (SAME(key, "barrel-tile")) {
        type = "grid";
        w = tw / texture_units(par, "cols", 6);
        h = th / texture_units(par, "rows", 5);
    } else if (SAME(key, "standing-seam") || SAME(key, "board-batten")) {
        type = "lines";
        w = h = tw / texture_units(par, SAME(key, "standing-seam") ? "panels" : "battens", 3);
        turn = modulus(turn + 90, 360);
    } else if (SAME(key, "lap-siding") || SAME(key, "log")) {
        type = "siding";
        w = h = th / (SAME(key, "log") ? texture_units(par, "rows", 6) : texture_units(par, "boards", 8));
    } else if (SAME(key, "wood-planks")) {
        type = "grid-offset";
        w = tw / 2;
        h = th / texture_units(par, "planks", texture_units(par, "rows", 16));
        setnum(p, "rowOffset", .37);
    } else if (SAME(key, "pavers") || SAME(key, "herringbone")) {
        type = "herringbone";
        h = th / (texture_units(par, "rows", 8) * sqrt(2));
        w = h * (SAME(key, "pavers") ? 2 : texture_units(par, "ratio", 4));
    } else if (SAME(key, "concrete") || SAME(key, "broom") || SAME(key, "stucco") || SAME(key, "asphalt") ||
               SAME(key, "terrazzo")) {
        type = "concrete";
        w = h = 6;
    } else if (SAME(key, "gravel") || SAME(key, "soil")) {
        type = "sand";
        w = h = 3;
    }
    setstr(p, "type", type);
    setnum(p, "width", round(w * 1000) / 1000);
    setnum(p, "height", round(h * 1000) / 1000);
    if (!SAME(type, "none")) {
        if (turn)
            setnum(p, "angle", turn);
        if (component(m, "offset", 0, 0) || component(m, "offset", 1, 0))
            put(p, "offset", copy(get(m, "offset")));
    }
    return p;
}
double hash3(int x, int y, unsigned seed) {
    uint32_t h = (uint32_t)x * 0x27d4eb2du ^ (uint32_t)y * 0x165667b1u ^ (seed + 0x3c6ef372u) * 0x9e3779b1u;
    h = (h ^ (h >> 15)) * 0x85ebca6bu;
    h = (h ^ (h >> 13)) * 0xc2b2ae35u;
    return (h ^ (h >> 16)) / 4294967296.;
}
static int wrap_index(int i, int d) {
    int j = i % d;
    return j < 0 ? j + d : j;
}
typedef struct {
    V point;
    double edge, r;
} Cell;
static Cell sample_cells(double u, double t, int cols, int rows, unsigned seed, double jitter) {
    double x = frac(u) * cols, y = frac(t) * rows, best = INFINITY;
    int b = 0, k = 0;
    V offset[9];
    Cell result = {0};
    for (int j = (int)y - 1; j <= (int)y + 1; j++)
        for (int i = (int)x - 1; i <= (int)x + 1; i++) {
            int a = wrap_index(i, cols), c = wrap_index(j, rows);
            V delta = v(x - i - .5 - (hash3(a, c, seed) - .5) * jitter,
                        y - j - .5 - (hash3(a, c, seed + 1) - .5) * jitter);
            double d = dot(delta, delta);
            offset[k] = delta;
            if (d < best) {
                best = d;
                b = k;
                result.r = hash3(a, c, seed + 2);
                result.point = delta;
            }
            k++;
        }
    result.edge = INFINITY;
    for (int i = 0; i < k; i++)
        if (i != b) {
            double len = dist(offset[i], offset[b]);
            if (len > 1e-10)
                result.edge = fmin(result.edge, (dot(offset[i], offset[i]) - best) / (2 * len));
        }
    return result;
}
Plank herringbone(double x, double y, int rows, int ratio) {
    rows = ((rows + ratio - 1) / ratio) * ratio;
    double w = 1. / (rows * sqrt(2)), l = w * ratio, a = (x + y) / sqrt(2), b = (y - x) / sqrt(2);
    int m0 = (int)floor((a - b + w + l) / (2 * l)), bands = rows / ratio;
    int tries[] = {0, -1, 1, -2};
    for (int i = 0; i < 4; i++) {
        int m = m0 + tries[i];
        for (int flip = 0; flip < 2; flip++) {
            double s = flip ? b + m * l - w : a - m * l, t = flip ? a - m * l : b + m * l;
            int row = (int)floor(t / w);
            s -= row * w;
            t -= row * w;
            if (s >= 0 && s < l)
                return (Plank){s / l, t / w, fmin(fmin(s, l - s), fmin(t, w - t)),
                               (wrap_index(row, rows) * bands + wrap_index(m, bands)) * 2 + flip};
        }
    }
    return (Plank){0};
}
typedef struct {
    const char *type;
    V tile;
    double w, h, shift;
    int ratio;
} Pattern;
static Pattern pattern_info(Json *pat) {
    const char *type = text(pat, "type");
    double w = clamp(number(pat, "width", 12), .05, 1e4), h = clamp(number(pat, "height", 12), .05, 1e4);
    Pattern a = {type, {w, h}, w, h, number(pat, "rowOffset", .5), (int)clamp(round(w / h), 1, 12)};
    if (SAME(type, "lines") || SAME(type, "crosshatch") || SAME(type, "siding"))
        a.tile.y = w;
    else if (SAME(type, "brick") || SAME(type, "grid-offset"))
        a.tile.y = h * 2;
    else if (SAME(type, "shingles"))
        a.tile.y = h * 3;
    else if (SAME(type, "grid-step")) {
        double shift = frac(number(pat, "rowOffset", .25));
        double n = shift < 1e-6 ? 1 : clamp(round(1 / shift), 1, 24);
        a.tile.y = h * n;
        a.shift = 1 / n;
    } else if (SAME(type, "herringbone"))
        a.tile.x = a.tile.y = a.ratio * h * sqrt(2);
    else if (SAME(type, "stone"))
        a.tile.x = a.tile.y = 4 * w;
    else if (SAME(type, "concrete"))
        a.tile.x = a.tile.y = 8 * w;
    else if (SAME(type, "sand"))
        a.tile.x = a.tile.y = 6 * w;
    return a;
}
static double line_distance(Pattern a, V pos) {
    const char *type = a.type;
    double x = pos.x, y = pos.y, w = a.w, h = a.h;
    if (SAME(type, "none"))
        return INFINITY;
    if (SAME(type, "lines"))
        return distance_to_line(y, w);
    if (SAME(type, "crosshatch"))
        return fmin(distance_to_line(x - y, w), distance_to_line(x + y, w)) / sqrt(2);
    if (SAME(type, "siding"))
        return fmin(distance_to_line(y, w), fabs(modulus(y, w) - fmin(.75, w * .12)));
    double u = frac(x / a.tile.x), t = frac(y / a.tile.y);
    if (SAME(type, "herringbone"))
        return herringbone(u, t, a.ratio, a.ratio).edge * a.tile.x;
    if (SAME(type, "stone"))
        return sample_cells(u, t, 4, 4, 23, .9).edge * w;
    if (SAME(type, "sand") || SAME(type, "concrete")) {
        bool sand = SAME(type, "sand");
        int n = sand ? 12 : 8;
        Cell c = sample_cells(u, t, n, n, sand ? 37 : 31, .95);
        double scale = a.tile.x / n;
        if (sand)
            return c.r < .8 ? (length(c.point) - .04 - c.r * .04) * scale : INFINITY;
        if (c.r < .4)
            return (length(c.point) - .03 - c.r * .1) * scale;
        double best = INFINITY;
        if (c.r < .75)
            for (int i = 0; i < 3; i++) {
                V p = rotate(v(.2, 0), c.r * 40 + i * 2 * PI / 3), q = rotate(p, 2 * PI / 3);
                best = fmin(best, dist(c.point, closest(c.point, p, q)));
            }
        return best * scale;
    }
    double row = floor(t * a.tile.y / h + 1e-12);
    if (SAME(type, "brick"))
        x -= row * .5 * w;
    if (SAME(type, "grid-offset") || SAME(type, "grid-step"))
        x -= row * a.shift * w;
    if (SAME(type, "shingles"))
        x -= row * w / 3;
    return fmin(distance_to_line(x, w), distance_to_line(y, h));
}
double pattern_distance(Json *pat, V pos) {
    return line_distance(pattern_info(pat), pos);
}

static double interpolate(double a, double b, double t) {
    return a + (b - a) * t;
}
static double ease(double t) {
    return t * t * (3 - 2 * t);
}
static double noise(double u, double t, int w, int h, unsigned seed) {
    double x = frac(u) * w, y = frac(t) * h, fx = ease(frac(x)), fy = ease(frac(y));
    int i = (int)x, j = (int)y, ii = (i + 1) % w, jj = (j + 1) % h;
    return interpolate(interpolate(hash3(i, j, seed), hash3(ii, j, seed), fx),
                       interpolate(hash3(i, jj, seed), hash3(ii, jj, seed), fx), fy);
}
static uint32_t mix_rgba(uint32_t a, uint32_t b, double t) {
    unsigned weight = (unsigned)clamp(256 * t + .5, 0, 256), other = 256 - weight;
    return ((((a & 0xff00ff) * other + (b & 0xff00ff) * weight) >> 8) & 0xff00ff) |
           (((((a >> 8) & 0xff00ff) * other + ((b >> 8) & 0xff00ff) * weight)) & 0xff00ff00);
}
static uint32_t scale_color(uint32_t c, double scale) {
    return (uint32_t)clamp((c & 255) * scale + .5, 0, 255) |
           ((uint32_t)clamp(((c >> 8) & 255) * scale + .5, 0, 255) << 8) |
           ((uint32_t)clamp(((c >> 16) & 255) * scale + .5, 0, 255) << 16);
}

enum TextureType { ARTWORK, AREA_RUG, FLAMES, WIRE_MESH };
typedef struct {
    int kind;
    unsigned seed;
    uint32_t base;
    const char *style;
    bool core;
} Generator;

static bool generator_init(Json *m, Generator *g) {
    static const char *const ids[] = {"furn-art", "furn-rug", "fx-flame", "chain-link"};
    int k = 0;
    while (k < COUNT(ids) && !is(m, "texture", ids[k]))
        k++;
    if (k >= COUNT(ids))
        return false;
    Json *a = get(m, "textureParams");
    g->kind = k;
    g->style = text(a, "style");
    g->core = flag(a, "core");
    g->seed = (unsigned)(int)clamp(num(a, "seed"), -2147483647, 2147483647);
    g->base = color(text(m, "color"), color(text(a, "color"), 0xd7c4b2));
    return true;
}

static double next_sample(uint64_t *seed) {
    *seed = (*seed * 16807) % 2147483647;
    return *seed / 2147483647.;
}
static uint32_t art_pixel(const Generator *g, double x, double y) {
    uint64_t seed = g->seed ? g->seed : 7;
    if (SAME(g->style, "landscape")) {
        uint32_t c = mix_rgba(0x9fc3d9, 0xf2dcc0, y / 300);
        if (hypot(x - 360, y - 170) < 34)
            c = mix_rgba(c, 0xfff0d2, .9);
        static const uint32_t hills[] = {0x7d9a8a, 0x5f7f68, 0x476650, 0x34503d};
        for (int i = 0; i < 4; i++)
            if (y > 250 + i * 55 - sin(x / (70 + i * 25) + i * 1.7) * (30 - i * 4) -
                        noise(x / 512., .1, 32, 1, g->seed + i) * 6)
                c = hills[i];
        return c;
    }
    if (SAME(g->style, "geometric")) {
        uint32_t c = 0xf3efe6;
        static const uint32_t colors[] = {0x1f3a5f, 0xc8553d, 0xf2a541, 0x2a9d8f, 0xe9e3d5};
        for (int i = 0; i < 9; i++) {
            double dx = x - next_sample(&seed) * 400, dy = y - next_sample(&seed) * 400,
                   s = 80 + next_sample(&seed) * 160;
            if (dx < 0 || dx > s || dy < 0 || dy > s)
                continue;
            bool inside0 = i % 3 == 0   ? hypot(dx - s / 2, dy - s / 2) < s / 2
                           : i % 3 == 1 ? dy <= s * .6
                                        : fabs(dx - s / 2) < dy * .5;
            if (inside0)
                c = colors[i % 5];
        }
        return c;
    }
    static const uint32_t colors[] = {0xd98e73, 0x3f5e74, 0xc9b27c, 0x8aa39b, 0x2e2b28, 0xe7c9b5};
    uint32_t c = 0xefe9dd;
    for (int i = 0; i < 14; i++) {
        double alpha = .55 + next_sample(&seed) * .4;
        int k = (int)(next_sample(&seed) * 6);
        double dx = x - next_sample(&seed) * 512, dy = y - next_sample(&seed) * 512;
        double w = 40 + next_sample(&seed) * 140, h = 20 + next_sample(&seed) * 90;
        V q = rotate(v(dx, dy), -next_sample(&seed) * PI);
        if (q.x * q.x / (w * w) + q.y * q.y / (h * h) < 1)
            c = mix_rgba(c, colors[k], alpha);
    }
    if (x >= 40 && x <= 470) {
        double t = (x - 40) / 430;
        for (int i = 0; i < 3; i++)
            t -= (40 + 420 * t - 60 * t * t + 70 * t * t * t - x) / (420 - 120 * t + 210 * t * t);
        double s = 1 - t, y0 = s * s * s * 420 + 3 * t * s * s * 300 + 3 * t * t * s * 480 + t * t * t * 120;
        if (fabs(y - y0) < 3)
            return 0x2e2b28;
    }
    return c;
}
static uint32_t rug_pixel(const Generator *g, double x, double y) {
    double dx = x - 256, dy = y - 256, d = hypot(dx, dy);
    if (SAME(g->style, "round")) {
        static const uint32_t rings[] = {0x5d6a72, 0xe4dccb, 0x9b5e4a, 0xe4dccb, 0x7c8a86, 0xefe7d6, 0x9b5e4a};
        double a = remainder(atan2(dy, dx), PI / 6);
        if (hypot((d * cos(a) - 60) / 22, d * sin(a) / 9) < 1)
            return 0xc99a4a;
        return rings[(int)clamp((256 - d) / 34, 0, 6)];
    }
    if (SAME(g->style, "modern")) {
        static const uint32_t colors[] = {0x3b4a5a, 0xb9a88c, 0x8d9a8f, 0x3b4a5a};
        for (int i = 0; i < 4; i++)
            if (y >= 70 + i * 110 && y < 70 + i * 110 + (i % 2 ? 18 : 42))
                return colors[i];
        return 0xd9d3c7;
    }
    if (SAME(g->style, "runner")) {
        if (fabs(dx) > 220 || fabs(dy) > 236)
            return 0x6e4a3c;
        if (fabs(dx) > 192 || fabs(dy) > 212)
            return 0xe3d8c3;
        if (fabs(dx) / 44 + fabs(remainder(y - 90, 66)) / 26 < 1)
            return 0xc9ad7a;
        return 0x4f5d66;
    }
    double border = 256 - fmax(fabs(dx), fabs(dy));
    return border < 22                 ? 0x5f6b70
           : border < 40               ? 0xe8e0cf
           : border < 52               ? 0x8f5845
           : border < 62               ? 0xe8e0cf
           : d < 60                    ? 0x7c8a86
           : fabs(dx) + fabs(dy) < 136 ? 0xe8e0cf
                                       : 0xd9cdb5;
}
static uint32_t flame_pixel(const Generator *g, double x, double y) {
    static const double outer[][3] = {{.5, .90, .26}, {.3, .66, .2},   {.7, .72, .2}, {.4, .5, .16},
                                      {.6, .44, .16}, {.16, .36, .12}, {.84, .4, .12}};
    static const double inner[][3] = {{.5, .62, .3}, {.38, .4, .18}, {.62, .45, .18}};
    double a = 0;
    uint32_t rgb = 0;
    const double (*points)[3] = g->core ? inner : outer;
    int total = g->core ? COUNT(inner) : COUNT(outer);
    for (int i = 0; i < total; i++) {
        const double *pt0 = points[i];
        double f = (.96 - y) / (pt0[1] - .01);
        if (f < 0 || f >= 1)
            continue;
        double w = pt0[2] * sqrt(1 - f) * (.15 + .75 * sin(pow(f, .6) * PI));
        double b =
            clamp(.5 + (w - fabs(x - pt0[0] - f * pt0[2] * .12)) * 22, 0, 1) * (1 - f) * (g->core ? .9 : .75);
        uint32_t c = g->core ? mix_rgba(0xfffce6, 0xff9628, f) : mix_rgba(0xffc45a, 0xe24a12, f * 1.42);
        if (b > 0) {
            rgb = mix_rgba(rgb, c, b / (a + b));
            a += b;
        }
    }
    return (uint32_t)clamp(a * 255, 0, 255) << 24 | rgb_times(rgb, g->base);
}
// Each triangle of an upright rectangular card spans the entire texture.
V card_uv(V3 p, V3 normal, V3 a, V3 b, V3 c) {
    V3 axis = {normal.z, 0, -normal.x};
    V3 q[] = {a, b, c};
    double left = INFINITY, right = -INFINITY, low = INFINITY, high = -INFINITY;
    for (int i = 0; i < COUNT(q); i++) {
        double x = dot3(q[i], axis);
        left = fmin(left, x);
        right = fmax(right, x);
        low = fmin(low, q[i].y);
        high = fmax(high, q[i].y);
    }
    return v((dot3(p, axis) - left) / fmax(1e-8, right - left), (high - p.y) / fmax(1e-8, high - low));
}
V texture_uv(const MaterialMap *map, V3 p, V3 normal) {
    V pos = v(p.x, -p.z);
    if (fabs(normal.y) < .9999) {
        V horizontal = unit(v(normal.z, -normal.x));
        V3 u = {horizontal.x, 0, horizontal.y}, up = normalized(normal3(normal, u));
        pos = v(dot3(u, p), dot3(up, p));
    }
    pos = rotate(sub(pos, map->offset), -map->angle);
    return v(pos.x / map->tile.x, -pos.y / map->tile.y);
}
uint32_t texture_color(const MaterialMap *map, V uv) {
    if (!map->pixels || !isfinite(uv.x) || !isfinite(uv.y))
        return map->color | 0xff000000u;
    int w = map->width, h = map->height;
    double x = frac(uv.x) * w - .5, y = frac(uv.y) * h - .5;
    int i = wrap_index((int)floor(x), w), j = wrap_index((int)floor(y), h), ii = (i + 1) % w, jj = (j + 1) % h;
    uint32_t *buf = map->pixels;
    return mix_rgba(mix_rgba(buf[j * w + i], buf[j * w + ii], frac(x)),
                    mix_rgba(buf[jj * w + i], buf[jj * w + ii], frac(x)), frac(y));
}

double texture_height(const MaterialMap *m, V uv) {
    if (!m->relief) {
        uint32_t c = texture_color(m, uv);
        return (.299 * ((c >> 16) & 255) + .587 * ((c >> 8) & 255) + .114 * (c & 255)) / 255.;
    }
    if (!isfinite(uv.x) || !isfinite(uv.y))
        return .5;
    double x = frac(uv.x) * m->width - .5, y = frac(uv.y) * m->height - .5;
    int i = wrap_index((int)floor(x), m->width), j = wrap_index((int)floor(y), m->height);
    int ii = (i + 1) % m->width, jj = (j + 1) % m->height;
    uint8_t *a = m->relief + j * m->width, *b = m->relief + jj * m->width;
    return interpolate(interpolate(a[i], a[ii], frac(x)), interpolate(b[i], b[ii], frac(x)), frac(y)) / 255;
}
bool material_pixels(MaterialMap *map, Json *p, int pixels, bool linework) {
    if (map->prepared)
        return map->pixels != NULL;
    map->prepared = true;
    Json *def = map->def;
    const char *key = text(def, "texture");
    if (!def || pixels < 1 || pixels > 2048)
        return false;
    if (!linework && !strncmp(key, "asset:", 6)) {
        Json *image0 = find_id(get(p, "textures"), key + 6);
        if (!image0 && is(p, "id", key + 6) && get(p, "dataUrl"))
            image0 = p;
        if (!decode_picture(image0, pixels, &map->pixels, &map->width, &map->height))
            return false;
        for (int i = 0; i < map->width * map->height; i++) {
            uint32_t c = map->pixels[i];
            map->pixels[i] = (c & 0xff000000u) | rgb_times(c, map->tint);
        }
        return true;
    }
    if (!linework && generate_texture(map, pixels))
        return true;
    Generator g = {0};
    Pattern pat = {0};
    Json *info = NULL;
    double weight = 0;
    uint32_t ink = 0;
    if (linework) {
        info = material_pattern(def);
        if (is(info, "type", "none")) {
            drop(info);
            return false;
        }
        pat = pattern_info(info);
        map->tile = pat.tile;
        map->angle = num(info, "angle") * PI / 180;
        map->offset = v(component(info, "offset", 0, 0), component(info, "offset", 1, 0));
        weight = number(info, "lineWeight", 1) * .075;
        ink = color(text(info, "lineColor"), 0);
    } else if (!generator_init(def, &g))
        return false;
    map->width = map->height = pixels;
    map->pixels = resize(NULL, sizeof(uint32_t) * (size_t)pixels * pixels);
    for (int y = 0; y < pixels; y++)
        for (int x = 0; x < pixels; x++) {
            double u = (x + .5) / pixels, t = (y + .5) / pixels;
            uint32_t c;
            if (linework) {
                double d = line_distance(pat, v(u * pat.tile.x, t * pat.tile.y)),
                       px = fmax(pat.tile.x, pat.tile.y) / pixels;
                c = mix_rgba(map->color, ink, .5 + (weight - d) / px);
            } else if (g.kind == ARTWORK)
                c = art_pixel(&g, u * 512, t * 512);
            else if (g.kind == AREA_RUG)
                c = scale_color(rug_pixel(&g, u * 512, t * 512), 1 + (hash3(x, y, 13) - .5) * .12);
            else if (g.kind == WIRE_MESH) {
                double d = fmin(distance_to_line(u - t, .5), distance_to_line(u + t, .5));
                uint32_t alpha = (uint32_t)clamp(255 * (.5 + (.0276 - d) * pixels), 0, 255);
                map->pixels[y * pixels + x] = (alpha << 24) | rgb_times(map->color, 0xebeeec);
                continue;
            } else {
                map->pixels[y * pixels + x] = flame_pixel(&g, u, t);
                continue;
            }
            if (!linework)
                c = rgb_times(c, *text(def, "tint") ? map->tint : g.base);
            map->pixels[y * pixels + x] = c | 0xff000000u;
        }
    drop(info);
    return true;
}

bool prepare_map(MaterialBook *book, int index, Json *p, int pixels, bool linework) {
    if (index < 0 || index >= book->n)
        return false;
    MaterialMap *m = book->maps + index;
    if (m->prepared)
        return m->pixels != NULL;
    const size_t limit = 64u * 1024u * 1024u;
    while (pixels >= 32 && book->bytes + (sizeof(uint32_t) + 1) * (size_t)pixels * pixels > limit)
        pixels /= 2;
    if (pixels < 32) {
        m->prepared = true;
        book->limited = true;
        return false;
    }
    if (!material_pixels(m, p, pixels, linework))
        return false;
    book->bytes += (sizeof(uint32_t) + (m->relief ? 1 : 0)) * (size_t)m->width * m->height;
    return true;
}

// The material dialog renders a small studio sample independently of the live
// scene. Coordinates and pattern offsets use the same inches as plan surfaces.
typedef struct {
    MaterialMap *map;
    V3 right, up, eye;
    int w, h;
    V center;
    double scale, sa, ca, contrast;
    uint32_t *pixels;
    float *depth;
    bool vector, mono;
} Studio;
typedef struct {
    V point, uv;
    V3 n;
    double depth;
} SwatchVertex;

static V sample_uv(Studio *s, V pos) {
    MaterialMap *m = s->map;
    pos = sub(pos, m->offset);
    return v((pos.x * s->ca + pos.y * s->sa) / m->tile.x, (pos.x * s->sa - pos.y * s->ca) / m->tile.y);
}
static double luminance(uint32_t c) {
    return (.2126 * ((c >> 16) & 255) + .7152 * ((c >> 8) & 255) + .0722 * (c & 255)) / 255.;
}
static uint32_t sample_light(Studio *s, V uv, V3 n, uint32_t bg, bool flat) {
    MaterialMap *m = s->map;
    uint32_t tex = texture_color(m, uv), base = tex & 0xffffff;
    double alpha = flat || s->vector ? 1 : m->opacity;
    if (!s->vector)
        alpha *= (tex >> 24) / 255.;
    if (!flat) {
        if (!s->vector && m->pixels && m->bump > 0) {
            double h = texture_height(m, uv), dx = texture_height(m, add(uv, v(1. / m->width, 0))) - h;
            double dy = texture_height(m, add(uv, v(0, 1. / m->height))) - h;
            n = normalized(plus(n, times((V3){-dx, dy, 0}, m->bump * 2)));
        }
        double d = fmax(0, dot3(n, (V3){-.4915, .7372, .4642}));
        if (s->vector)
            base = scale_color(base, 1 - .7 * s->contrast * (1 - d));
        else {
            double lens = 1 - clamp(n.z, 0, 1), f = pow(lens, 5);
            double gloss = 1 - m->rough,
                   highlight = pow(fmax(0, dot3(n, (V3){-.2872, .4308, .8553})), 5 + 310 * gloss * gloss);
            double light = (.44 + .54 * d + .08 * n.y) * (1 - m->metal * .56);
            V3 r = plus(times(n, 2 * n.z), (V3){0, 0, -1});
            double window = clamp(1 - (fabs(r.x + .57) / .21 + fabs(r.y - .43) / .62), 0, 1);
            double env = clamp(.57 + .25 * r.y + .18 * tanh(8 * (r.y + .18)) + window * .85, 0, 1.4);
            double spec = (.06 + .63 * gloss + .31 * m->metal) * highlight + .34 * f;
            double sheen = gloss * (.05 + .32 * m->metal);
            base = scale_color(base, light + m->metal * env * .68);
            base = mix_rgba(base, scale_color(0xe7f0ff, env), sheen);
            base = mix_rgba(base, 0xffffff, spec);
            if (m->glow > 0)
                base = mix_rgba(base, m->light, 1 - exp(-m->glow));
            alpha *= 1 - clamp(m->transmission, 0, 1) * .64;
            alpha += f * (1 - alpha);
        }
    }
    if (s->mono)
        base = scale_color(0xffffff, luminance(base));
    return mix_rgba(bg, base, alpha) & 0xffffff;
}

static SwatchVertex studio_vertex(Studio *s, V3 pos, V3 normal, V uv) {
    V xy0 = v(dot3(pos, s->right), -dot3(pos, s->up));
    V3 sn = {dot3(normal, s->right), dot3(normal, s->up), dot3(normal, s->eye)};
    return (SwatchVertex){add(s->center, mul(xy0, s->scale)), sample_uv(s, uv), sn, dot3(pos, s->eye)};
}
static uint32_t studio_bg(Studio *s, int x, int y) {
    uint32_t bg = ui_palette.dark ? (s->vector ? 0x4a4a4c : 0x363639) : s->vector ? 0xffffff : 0xeae8e5;
    return scale_color(bg, 1.03 - .08 * y / s->h + .02 * x / s->w);
}
static void swatch_triangle(Studio *s, SwatchVertex a, SwatchVertex b, SwatchVertex c) {
    V ab = sub(b.point, a.point), ac = sub(c.point, a.point);
    double den = cross(ab, ac);
    if (fabs(den) < 1e-10)
        return;
    int x0 = (int)fmax(0, floor(fmin(a.point.x, fmin(b.point.x, c.point.x))));
    int x1 = (int)fmin(s->w - 1, ceil(fmax(a.point.x, fmax(b.point.x, c.point.x))));
    int y0 = (int)fmax(0, floor(fmin(a.point.y, fmin(b.point.y, c.point.y))));
    int y1 = (int)fmin(s->h - 1, ceil(fmax(a.point.y, fmax(b.point.y, c.point.y))));
    for (int j = y0; j <= y1; j++)
        for (int i = x0; i <= x1; i++) {
            V q = sub(v(i + .5, j + .5), a.point);
            double t = cross(q, ac) / den, u = cross(ab, q) / den, w = 1 - t - u;
            if (t < -1e-8 || u < -1e-8 || w < -1e-8)
                continue;
            int k = j * s->w + i;
            double z = a.depth * w + b.depth * t + c.depth * u;
            if (z <= s->depth[k])
                continue;
            s->depth[k] = (float)z;
            V uv = add(mul(a.uv, w), add(mul(b.uv, t), mul(c.uv, u)));
            V3 n = normalized(plus(times(a.n, w), plus(times(b.n, t), times(c.n, u))));
            if (n.z < 0)
                n = times(n, -1);
            s->pixels[k] = sample_light(s, uv, n, studio_bg(s, i, j), false);
        }
}
static void sample_face(Studio *s, V3 normal, double length0, double d) {
    V3 center = times(normal, d), u = fabs(normal.y) > .9 ? (V3){1, 0, 0} : (V3){normal.z, 0, -normal.x};
    V3 up = normal3(normal, u);
    SwatchVertex verts[4];
    for (int i = 0; i < 4; i++) {
        double x = (i & 1 ? .5 : -.5) * length0, y = (i & 2 ? .5 : -.5) * length0;
        verts[i] = studio_vertex(s, plus(center, plus(times(u, x), times(up, y))), normal, v(x, y));
    }
    swatch_triangle(s, verts[0], verts[1], verts[2]);
    swatch_triangle(s, verts[2], verts[1], verts[3]);
}
// A curved profile revolved about the vertical axis forms the pot, lid and sphere.
// The spout and handle follow curved centre lines with a changing tube radius.
static void studio_row(Studio *s, SwatchVertex prev[81], bool start, V3 center, V tangent, V normal,
                       double radius, double length0, double h, bool tube) {
    SwatchVertex cur[81];
    for (int i = 0; i < COUNT(cur); i++) {
        double u = i / (COUNT(cur) - 1.), t = (u - .5) * PI * 2;
        V3 axis = tube ? (V3){-tangent.y, tangent.x, 0} : (V3){1, 0, 0};
        V3 outward = plus(times(axis, sin(t)), (V3){0, 0, cos(t)});
        V3 n = tube ? outward : plus(times(outward, normal.x), (V3){0, normal.y, 0});
        cur[i] = studio_vertex(s, plus(center, times(outward, radius)), n, v((u - .5) * length0, h));
        if (i && !start) {
            swatch_triangle(s, prev[i - 1], prev[i], cur[i - 1]);
            swatch_triangle(s, cur[i - 1], prev[i], cur[i]);
        }
    }
    memcpy(prev, cur, sizeof cur);
}
static void sample_sphere(Studio *s) {
    SwatchVertex row[81];
    for (int j = 0; j <= 40; j++) {
        double t = (j / 40. - .5) * PI;
        studio_row(s, row, j == 0, (V3){0, 15 * sin(t), 0}, v(0, 0), v(cos(t), sin(t)), 15 * cos(t), PI * 30,
                   15 * t, false);
    }
}
static V3 profile_point(const V3 *path, int n, double u) {
    int i = (int)clamp(floor(u), 0, n - 2);
    V3 a = path[i ? i - 1 : 0], b = path[i], c = path[i + 1], d = path[i + 2 < n ? i + 2 : n - 1];
    double t = clamp(u - i, 0, 1), q = t * t, r = q * t;
    return plus(plus(times(a, .5 * (-t + 2 * q - r)), times(b, 1 - 2.5 * q + 1.5 * r)),
                plus(times(c, .5 * (t + 4 * q - 3 * r)), times(d, .5 * (r - q))));
}
static void sample_curve(Studio *s, const V3 *path, int n, bool tube) {
    SwatchVertex row[81];
    double length0 = 0;
    V prev = {0};
    for (int i = 0; i <= (n - 1) * 5; i++) {
        double f = i * .2;
        V3 a = profile_point(path, n, f - .01), b = profile_point(path, n, f),
           c = profile_point(path, n, f + .01);
        V dir = unit(v(c.x - a.x, c.y - a.y)), pos = v(b.x, b.y);
        if (i)
            length0 += dist(prev, pos);
        prev = pos;
        studio_row(s, row, !i, (V3){tube ? b.x : 0, b.y, 0}, dir, v(dir.y, -dir.x), fmax(0, tube ? b.z : b.x),
                   tube ? 9 : 48, tube ? length0 : b.y, tube);
    }
}
static void sample_teapot(Studio *s) {
    static const V3 body[] = {{0, -7},     {6.4, -7},  {7.2, -6.7}, {7.15, -6.3}, {8.6, -5.3},
                              {9.8, -3.8}, {10, -1.5}, {9.1, 1.9},  {7.9, 4.6},   {7.9, 5.35},
                              {7.3, 5.55}, {7, 5.4},   {6.95, 5.05}};
    static const V3 top[] = {{0, 5},   {6.85, 5.2}, {6.9, 5.58}, {6.6, 5.82}, {3.3, 6.7},
                             {1, 7.3}, {1.5, 8.3},  {1.75, 8.9}, {1.29, 9.5}, {0, 9.8}};
    static const V3 grip[] = {{-7.5, 3.2, .92},  {-10.9, 4.1, 1.12},  {-14.4, 3.6, .95},  {-15.5, 1.7, .92},
                              {-14.2, -1.5, .9}, {-11.5, -3.8, 1.08}, {-8.55, -4.8, 1.27}};
    static const V3 spout[] = {{7.4, -2, 3.05},    {10.8, -1.22, 2.55}, {12.5, 1.1, 1.77},
                               {13.65, 4, 1.15},   {15.55, 5.48, 1.2},  {16.35, 5.95, 1.68},
                               {16.32, 6.1, 1.46}, {15.48, 5.6, .94},   {14.1, 4.6, .85}};
    sample_curve(s, body, COUNT(body), false);
    sample_curve(s, top, COUNT(top), false);
    sample_curve(s, grip, COUNT(grip), true);
    sample_curve(s, spout, COUNT(spout), true);
}

bool sample_preview(SpecPreview *p, HDC dc, RECT r, MaterialMap *map, Json *image0) {
    int w = r.right - r.left, h = r.bottom - r.top;
    if (!dc || !map->def || w < 1 || h < 1 || w > 4096 || h > 4096 || w * h > 4194304)
        return false;
    bool flat = p->technique >= 4;
    bool vector = p->technique == 5 || (!flat && p->weights);
    const char *key = text(map->def, "texture");
    Json *source = plan();
    if (!strncmp(key, "asset:", 6)) {
        if (image0 && is(image0, "id", key + 6))
            source = image0;
        else if (!find_id(get(source, "textures"), key + 6))
            source = app.catalog;
    }
    material_pixels(map, source, 256, vector);
    double cy = cos(p->yaw), sy = sin(p->yaw), ct = cos(p->pitch), st = sin(p->pitch);
    double span[] = {36, 35, 45, 62, 48, 48};
    int shape = (int)clamp(p->technique, 0, COUNT(span) - 1);
    Studio s = {.map = map,
                .w = w,
                .h = h,
                .center = add(v(w * .5, h * .5), p->pan),
                .right = {cy, 0, -sy},
                .eye = {sy * ct, st, cy * ct},
                .vector = vector,
                .mono = p->monochrome,
                .scale = fmin(w, h) / span[shape] * clamp(p->scale, .1, 30),
                .sa = sin(map->angle),
                .ca = cos(map->angle)};
    s.up = normal3(s.eye, s.right);
    if (vector) {
        Json *pattern = material_pattern(map->def);
        s.contrast = clamp(number(pattern, "shading", 50) / 100, 0, 1);
        drop(pattern);
    }
    size_t n = (size_t)w * h;
    s.pixels = resize(NULL, n * sizeof *s.pixels);
    if (flat) {
        for (int j = 0; j < h; j++)
            for (int i = 0; i < w; i++) {
                V uv = sample_uv(&s, v((i + .5 - s.center.x) / s.scale, (s.center.y - j - .5) / s.scale));
                s.pixels[j * w + i] =
                    sample_light(&s, uv, (V3){0, 0, 1}, ((i / 10 + j / 10) & 1) ? 0xeeeeee : 0xcccccc, true);
            }
    } else {
        s.depth = resize(NULL, n * sizeof *s.depth);
        double base = shape == 0 ? 7 : shape == 1 ? 15 : shape == 2 ? 12 : 0;
        for (int j = 0; j < h; j++)
            for (int i = 0; i < w; i++) {
                double x = (i - s.center.x) / s.scale, y = (j - s.center.y) / s.scale - base * ct;
                double d = (x - 1.5) * (x - 1.5) / 120 + y * y / (4 + 48 * st * st);
                s.depth[j * w + i] = -INFINITY;
                s.pixels[j * w + i] = scale_color(studio_bg(&s, i, j), vector || !base ? 1 : 1 - .33 * exp(-d));
            }
        if (!shape)
            sample_teapot(&s);
        else if (shape == 1)
            sample_sphere(&s);
        else if (shape == 2) {
            const V3 normals[] = {{1, 0, 0}, {-1, 0, 0}, {0, 1, 0}, {0, -1, 0}, {0, 0, 1}, {0, 0, -1}};
            for (int k = 0; k < COUNT(normals); k++)
                if (dot3(s.eye, normals[k]) > 0)
                    sample_face(&s, normals[k], 24, 12);
        } else
            sample_face(&s, (V3){0, 1, 0}, 42, 0);
        if (vector) {
            for (int j = 1; j < h - 1; j++)
                for (int i = 1; i < w - 1; i++) {
                    int t = j * w + i;
                    if (!isfinite(s.depth[t]))
                        continue;
                    if (!isfinite(s.depth[t + 1]) || !isfinite(s.depth[t - 1]) || !isfinite(s.depth[t - w]) ||
                        !isfinite(s.depth[t + w]))
                        s.pixels[t] = 0x222222;
                }
        }
        free(s.depth);
    }
    BITMAPINFO bi = {.bmiHeader = {.biSize = sizeof(BITMAPINFOHEADER),
                                   .biWidth = w,
                                   .biHeight = -h,
                                   .biPlanes = 1,
                                   .biBitCount = 32,
                                   .biCompression = BI_RGB}};
    int done = SetDIBitsToDevice(dc, r.left, r.top, w, h, 0, 0, 0, h, s.pixels, &bi, DIB_RGB_COLORS);
    free(s.pixels);
    return done > 0;
}

bool encode_pixels(FILE *f, BYTE *pixels, int width, int height, Json *options) {
    if (!f || !pixels || width < 1 || height < 1 || width > 16384 || height > 16384 ||
        (size_t)width * height > 64000000)
        return false;
    if (is(options, "format", "webp"))
        return write_webp(f, pixels, width, height, (int)clamp(number(options, "quality", 92), 10, 100));
    if (*text(options, "format") && !is(options, "format", "jpg") && !is(options, "format", "png"))
        return false;
    HRESULT init = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    IWICImagingFactory *factory = NULL;
    bool ok = false;
    if (SUCCEEDED(CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                                   &IID_IWICImagingFactory, (void **)&factory))) {
        IStream *stream =
            image_stream(factory, pixels, (UINT)width, (UINT)height, flag(options, "alpha"), options);
        if (stream) {
            HGLOBAL memory = NULL;
            STATSTG stat = {0};
            if (SUCCEEDED(IStream_Stat(stream, &stat, STATFLAG_NONAME)) &&
                SUCCEEDED(GetHGlobalFromStream(stream, &memory))) {
                BYTE *data = GlobalLock(memory);
                if (data) {
                    size_t len = (size_t)stat.cbSize.QuadPart;
                    ok = fwrite(data, 1, len, f) == len;
                    GlobalUnlock(memory);
                }
            }
            IStream_Release(stream);
        }
        IWICImagingFactory_Release(factory);
    }
    if (SUCCEEDED(init))
        CoUninitialize();
    return ok;
}
bool write_pixels(FILE *f, BYTE *pixels, int width, int height) {
    return encode_pixels(f, pixels, width, height, NULL);
}

// Radiance panoramas retain the original shared-exponent RGBE bytes.
// Header and scan-line readers advance only within the embedded file.
typedef struct {
    const BYTE *p, *end;
} HdrInput;
static bool hdr_line(HdrInput *in, char line[1024]) {
    const BYTE *end = memchr(in->p, '\n', (size_t)(in->end - in->p));
    if (!end || end - in->p >= 1024)
        return false;
    size_t len = (size_t)(end - in->p);
    if (len && in->p[len - 1] == '\r')
        len--;
    if (memchr(in->p, 0, len))
        return false;
    memcpy(line, in->p, len);
    line[len] = 0;
    in->p = end + 1;
    return true;
}
static bool hdr_row(HdrInput *in, BYTE *row, int count0) {
    if (in->end - in->p < 4)
        return false;
    const BYTE *h = in->p;
    if (count0 >= 8 && h[0] == 2 && h[1] == 2 && h[2] < 128) {
        if (((h[2] << 8) | h[3]) != count0)
            return false;
        in->p += 4;
        for (int ch = 0; ch < 4; ch++) {
            int col = 0;
            while (col < count0) {
                if (in->p == in->end)
                    return false;
                int run = *in->p++;
                bool same = run > 128;
                if (same)
                    run -= 128;
                if (!run || run > count0 - col || in->end - in->p < (same ? 1 : run))
                    return false;
                for (int i = 0; i < run; i++)
                    row[(col + i) * 4 + ch] = in->p[same ? 0 : i];
                in->p += same ? 1 : run;
                col += run;
            }
        }
    } else {
        int shift = 0;
        for (int i = 0; i < count0;) {
            const BYTE *p = in->p;
            if (in->end - p < 4)
                return false;
            in->p += 4;
            if (p[0] == 1 && p[1] == 1 && p[2] == 1) {
                if (!i || shift > 16)
                    return false;
                int run = p[3] << shift;
                if (run > count0 - i)
                    return false;
                for (int k = 0; k < run; k++)
                    memcpy(row + 4 * (i + k), row + 4 * (i - 1), 4);
                i += run;
                shift += 8;
            } else {
                memcpy(row + 4 * i++, p, 4);
                shift = 0;
            }
        }
    }
    return true;
}
bool read_hdr(const BYTE *data, size_t length0, uint32_t **pixels, int *width, int *height) {
    *pixels = NULL;
    *width = *height = 0;
    if (!data || length0 < 16 || length0 > 12u * 1024 * 1024)
        return false;
    HdrInput in = {data, data + length0};
    char line[1024];
    if (!hdr_line(&in, line) || (!SAME(line, "#?RADIANCE") && !SAME(line, "#?RGBE")))
        return false;
    bool found = false;
    for (;;) {
        if (in.p - data > 65536 || !hdr_line(&in, line))
            return false;
        if (!*line)
            break;
        if (SAME(line, "FORMAT=32-bit_rle_rgbe"))
            found = true;
    }
    char sign1, sign2, axis1, axis2, tail;
    int n1, n2;
    if (!found || !hdr_line(&in, line) ||
        sscanf(line, " %c%c %6d %c%c %6d %c", &sign1, &axis1, &n1, &sign2, &axis2, &n2, &tail) != 6 ||
        (axis1 != 'Y' && axis1 != 'X') || axis2 != (axis1 == 'X' ? 'Y' : 'X') ||
        (sign1 != '-' && sign1 != '+') || (sign2 != '-' && sign2 != '+') || n1 < 1 || n2 < 1 || n1 > 16384 ||
        n2 > 16384 || (size_t)n1 * n2 > 16777216)
        return false;
    int w = axis1 == 'X' ? n1 : n2, h = axis1 == 'X' ? n2 : n1;
    uint32_t *out = malloc((size_t)w * h * sizeof *out);
    BYTE *row = malloc((size_t)n2 * 4);
    bool ok = out && row;
    for (int i = 0; i < n1 && ok; i++) {
        if (!hdr_row(&in, row, n2)) {
            ok = false;
            break;
        }
        int m = sign1 == '+' ? i : n1 - 1 - i;
        for (int j = 0; j < n2; j++) {
            int k = sign2 == '+' ? j : n2 - 1 - j;
            int x = axis1 == 'X' ? m : k, y = h - 1 - (axis1 == 'X' ? k : m);
            const BYTE *v0 = row + 4 * j;
            out[y * w + x] = ((uint32_t)v0[3] << 24) | ((uint32_t)v0[0] << 16) | ((uint32_t)v0[1] << 8) | v0[2];
        }
    }
    free(row);
    if (!ok) {
        free(out);
        return false;
    }
    *width = w;
    *height = h;
    *pixels = out;
    return true;
}
bool import_hdr(const wchar_t *path, Json *img) {
    WIN32_FILE_ATTRIBUTE_DATA attr;
    if (!GetFileAttributesExW(path, GetFileExInfoStandard, &attr) || attr.nFileSizeHigh ||
        attr.nFileSizeLow < 16 || attr.nFileSizeLow > 12u * 1024 * 1024)
        return false;
    FILE *f = _wfopen(path, L"rb");
    if (!f)
        return false;
    DWORD bytes = attr.nFileSizeLow;
    BYTE *data = malloc(bytes);
    uint32_t *pixels = NULL;
    int w = 0, h = 0;
    bool ok = data && fread(data, 1, bytes, f) == bytes && fgetc(f) == EOF && !ferror(f) &&
              read_hdr(data, bytes, &pixels, &w, &h) &&
              embed_bytes(img, data, bytes, "data:application/octet-stream;base64,");
    free(pixels);
    free(data);
    fclose(f);
    if (ok) {
        char name[1024] = {0};
        const wchar_t *base = wcsrchr(path, L'\\');
        if (!WideCharToMultiByte(CP_UTF8, 0, base ? base + 1 : path, -1, name, COUNT(name), NULL, NULL))
            strcpy(name, "Panorama");
        setstr(img, "name", name);
        setnum(img, "width", w);
        setnum(img, "height", h);
        setbool(img, "hdr", true);
    }
    return ok;
}
static bool decode_hdr(const char *url, uint32_t **out, int *w, int *h) {
    const char *prefix = strstr(url, ";base64,");
    if (!prefix || prefix - url > 72 || strncmp(url, "data:", 5))
        return false;
    const char *base = prefix + 8;
    size_t len = strlen(base);
    DWORD bytes = 0;
    if (!len || len > 16u * 1024 * 1024 ||
        !CryptStringToBinaryA(base, (DWORD)len, CRYPT_STRING_BASE64, NULL, &bytes, NULL, NULL) || !bytes)
        return false;
    BYTE *raw = malloc(bytes);
    bool ok = raw && CryptStringToBinaryA(base, (DWORD)len, CRYPT_STRING_BASE64, raw, &bytes, NULL, NULL) &&
              read_hdr(raw, bytes, out, w, h);
    free(raw);
    return ok;
}

// Only the UI thread installs or replaces a decoded panorama. In-flight
// ray tracing jobs keep their own references until they have stopped.
typedef struct {
    volatile LONG refs;
    char *src;
    bool hdr;
    uint32_t *pixels;
    int w, h;
} Backdrop;
static Backdrop *active_backdrop;
static void release_backdrop(Backdrop *b) {
    if (b && !InterlockedDecrement(&b->refs)) {
        free(b->src);
        free(b->pixels);
        free(b);
    }
}
void clear_backdrop(void) {
    release_backdrop(active_backdrop);
    active_backdrop = NULL;
}
void sky_free(Sky *s) {
    release_backdrop(s->image);
    *s = (Sky){0};
}
void backdrop_image(Sky *s, Json *asset) {
    const char *data = text(asset, "src");
    size_t length0 = strlen(data);
    bool hdr = flag(asset, "hdr");
    if (!length0 || length0 > 16u * 1024 * 1024)
        return;
    Backdrop *b = active_backdrop;
    if (!b || b->hdr != hdr || !SAME(b->src, data)) {
        clear_backdrop();
        b = calloc(1, sizeof *b);
        if (!b)
            return;
        b->refs = 1;
        b->hdr = hdr;
        b->src = resize(NULL, length0 + 1);
        memcpy(b->src, data, length0 + 1);
        if (hdr)
            decode_hdr(data, &b->pixels, &b->w, &b->h);
        else {
            Json *ref = node(OBJECT);
            setstr(ref, "dataUrl", data);
            decode_picture(ref, 4096, &b->pixels, &b->w, &b->h);
            drop(ref);
        }
        active_backdrop = b;
    }
    InterlockedIncrement(&b->refs);
    s->image = b;
    s->pixels = b->pixels;
    s->w = b->w;
    s->h = b->h;
    s->hdr = hdr;
}
