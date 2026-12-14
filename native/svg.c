#define COBJMACROS
#include "layout.h"
#include <wincodec.h>
#include <d2d1.h>
#include <shlwapi.h>
#include <xmllite.h>
#include <wctype.h>
#include <stddef.h>

/* The Windows SDK exposes opaque Direct2D interfaces to C. These partial
   COM method tables follow ID2D1Factory in d2d1.h, ID2D1RenderTarget in
   d2d1.h and ID2D1DeviceContext5 in d2d1_3.h. QueryInterface must succeed
   before calling any of the extended methods. */
typedef struct SvgFactory SvgFactory;
typedef struct SvgTarget SvgTarget;
typedef struct {
    void(STDMETHODCALLTYPE *reserved[13])(void);
    HRESULT(STDMETHODCALLTYPE *create_wic)(SvgFactory *, IWICBitmap *, const D2D1_RENDER_TARGET_PROPERTIES *,
                                           IUnknown **);
} SvgFactoryOps;
struct SvgFactory {
    const SvgFactoryOps *methods;
};
typedef struct {
    void(STDMETHODCALLTYPE *reserved[30])(void);
    void(STDMETHODCALLTYPE *transform)(SvgTarget *, const D2D1_MATRIX_3X2_F *);
    void(STDMETHODCALLTYPE *reserved2[16])(void);
    void(STDMETHODCALLTYPE *clear)(SvgTarget *, const D2D1_COLOR_F *);
    void(STDMETHODCALLTYPE *begin)(SvgTarget *);
    HRESULT(STDMETHODCALLTYPE *end)(SvgTarget *, UINT64 *, UINT64 *);
    void(STDMETHODCALLTYPE *reserved3[65])(void);
    HRESULT(STDMETHODCALLTYPE *create_svg)(SvgTarget *, IStream *, D2D1_SIZE_F, IUnknown **);
    void(STDMETHODCALLTYPE *draw_svg)(SvgTarget *, IUnknown *);
} SvgTargetOps;
struct SvgTarget {
    const SvgTargetOps *methods;
};
static const IID iid_factory = {0x06152247, 0x6f50, 0x465a, {0x92, 0x45, 0x11, 0x8b, 0xfd, 0x3b, 0x60, 0x07}};
static const IID iid_context = {0x7836d248, 0x68cc, 0x4df6, {0xb9, 0xe8, 0xde, 0x99, 0x1b, 0xf6, 0x2e, 0xb7}};

_Static_assert(offsetof(SvgFactoryOps, create_wic) == 13 * sizeof(void (*)(void)), "ID2D1Factory");
_Static_assert(offsetof(SvgTargetOps, create_svg) == 115 * sizeof(void (*)(void)), "ID2D1DeviceContext5");
static const IID iid_reader = {0x7279fc81, 0x709d, 0x4095, {0xb6, 0x3d, 0x69, 0xfe, 0x4b, 0x0d, 0x90, 0x30}};

static double svg_length(const wchar_t *s) {
    wchar_t *end;
    double x = wcstod(s, &end);
    if (end == s || !(x > 0) || !isfinite(x))
        return 0;
    while (iswspace(*end))
        ++end;
    if (!*end || !_wcsicmp(end, L"px"))
        return x;
    if (!_wcsicmp(end, L"in"))
        return x * 96;
    if (!_wcsicmp(end, L"cm"))
        return x * (96 / 2.54);
    if (!_wcsicmp(end, L"mm"))
        return x * (96 / 25.4);
    if (!_wcsicmp(end, L"pt"))
        return x * (96 / 72.);
    if (!_wcsicmp(end, L"pc"))
        return x * 16;
    return 0;
}
static V svg_box(const wchar_t *s) {
    double values[4];
    for (int i = 0; i < 4; i++) {
        s += wcsspn(s, L" \t\r\n,");
        wchar_t *end;
        values[i] = wcstod(s, &end);
        if (end == s || !isfinite(values[i]) || fabs(values[i]) > 1e9)
            return v(0, 0);
        s = end;
    }
    return values[2] > 0 && values[3] > 0 ? v(values[2], values[3]) : v(0, 0);
}
/* Read the outer drawing size before allocating any bitmap. Do not
   resolve external files, process DTDs, or load active content. */
static bool svg_viewport(IStream *src, D2D1_SIZE_F *size) {
    IXmlReader *reader = NULL;
    if (FAILED(CreateXmlReader(&iid_reader, (void **)&reader, NULL)))
        return false;
    bool valid =
        SUCCEEDED(IXmlReader_SetProperty(reader, XmlReaderProperty_DtdProcessing, DtdProcessing_Prohibit)) &&
        SUCCEEDED(IXmlReader_SetProperty(reader, XmlReaderProperty_MaxElementDepth, 64)) &&
        SUCCEEDED(IXmlReader_SetProperty(reader, XmlReaderProperty_XmlResolver, 0)) &&
        SUCCEEDED(IXmlReader_SetInput(reader, (IUnknown *)src));
    XmlNodeType type;
    HRESULT hr = S_OK;
    double w = 0, h = 0;
    V box = {0};
    int elements = 0, attrs = 0;
    while (valid && (hr = IXmlReader_Read(reader, &type)) == S_OK) {
        if (type == XmlNodeType_ProcessingInstruction || type == XmlNodeType_DocumentType) {
            valid = false;
            break;
        }
        if (type != XmlNodeType_Element)
            continue;
        const wchar_t *name = NULL, *value = NULL;
        if (++elements > 50000 || FAILED(IXmlReader_GetLocalName(reader, &name, NULL)) ||
            (elements == 1 && wcscmp(name, L"svg")) || !_wcsicmp(name, L"script") ||
            !_wcsicmp(name, L"foreignObject")) {
            valid = false;
            break;
        }
        hr = IXmlReader_MoveToFirstAttribute(reader);
        while (hr == S_OK) {
            if (++attrs > 300000 || FAILED(IXmlReader_GetLocalName(reader, &name, NULL)) ||
                FAILED(IXmlReader_GetValue(reader, &value, NULL))) {
                valid = false;
                break;
            }
            if (!_wcsicmp(name, L"href") && value[wcsspn(value, L" \t\r\n")] != '#') {
                valid = false;
                break;
            }
            if (elements == 1) {
                if (!wcscmp(name, L"width"))
                    w = svg_length(value);
                else if (!wcscmp(name, L"height"))
                    h = svg_length(value);
                else if (!wcscmp(name, L"viewBox"))
                    box = svg_box(value);
            }
            hr = IXmlReader_MoveToNextAttribute(reader);
        }
        if (FAILED(hr) || FAILED(IXmlReader_MoveToElement(reader)))
            valid = false;
    }
    IXmlReader_Release(reader);
    if (!valid || hr != S_FALSE || !elements)
        return false;
    if (box.x > 0 && box.y > 0) {
        if (!w)
            w = h ? h * box.x / box.y : box.x;
        if (!h)
            h = w * box.y / box.x;
    }
    if (!w)
        w = 300;
    if (!h)
        h = 150;
    if (!isfinite(w + h) || fmax(w, h) > 1e7 || fmin(w, h) < .001)
        return false;
    size->width = (FLOAT)w;
    size->height = (FLOAT)h;
    return SUCCEEDED(IStream_Seek(src, (LARGE_INTEGER){0}, STREAM_SEEK_SET, NULL));
}
static bool draw_vector(IWICBitmap *bitmap, IStream *src, D2D1_SIZE_F size, int w, int h, float shift) {
    SvgFactory *factory = NULL;
    SvgTarget *t = NULL;
    IUnknown *target = NULL, *doc = NULL;
    D2D1_RENDER_TARGET_PROPERTIES p = {0};
    p.pixelFormat.format = DXGI_FORMAT_B8G8R8A8_UNORM;
    p.pixelFormat.alphaMode = D2D1_ALPHA_MODE_PREMULTIPLIED;
    p.dpiX = p.dpiY = 96;
    bool ok = SUCCEEDED(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, &iid_factory, NULL,
                                          (void **)&factory)) &&
              SUCCEEDED(factory->methods->create_wic(factory, bitmap, &p, &target)) &&
              SUCCEEDED(IUnknown_QueryInterface(target, &iid_context, (void **)&t)) &&
              SUCCEEDED(t->methods->create_svg(t, src, size, &doc));
    if (ok) {
        D2D1_MATRIX_3X2_F transform = {0};
        transform._11 = (FLOAT)w / size.width;
        transform._22 = (FLOAT)h / size.height;
        transform._31 = transform._32 = shift;
        t->methods->begin(t);
        t->methods->clear(t, NULL);
        t->methods->transform(t, &transform);
        t->methods->draw_svg(t, doc);
        ok = SUCCEEDED(t->methods->end(t, NULL, NULL));
    }
    if (doc)
        IUnknown_Release(doc);
    if (t)
        IUnknown_Release((IUnknown *)t);
    if (target)
        IUnknown_Release(target);
    if (factory)
        IUnknown_Release((IUnknown *)factory);
    return ok;
}
bool svg_picture(IWICImagingFactory *factory, const wchar_t *path, int limit, uint32_t **pixels, int *width,
                 int *height) {
    if (!factory || limit < 1 || limit > 4096)
        return false;
    IStream *src = NULL;
    if (FAILED(SHCreateStreamOnFileEx(path, STGM_READ | STGM_SHARE_DENY_WRITE, 0, FALSE, NULL, &src)))
        return false;
    STATSTG stat = {0};
    D2D1_SIZE_F size = {0};
    bool ok = SUCCEEDED(IStream_Stat(src, &stat, STATFLAG_NONAME)) && stat.cbSize.QuadPart > 0 &&
              stat.cbSize.QuadPart <= 8u * 1024u * 1024u && svg_viewport(src, &size);
    IWICBitmap *bitmap = NULL;
    if (ok) {
        double scale = fmin(1, limit / fmax(size.width, size.height));
        int w = (int)fmax(1, round(size.width * scale)), h = (int)fmax(1, round(size.height * scale));
        ok = SUCCEEDED(IWICImagingFactory_CreateBitmap(factory, w, h, &GUID_WICPixelFormat32bppPBGRA,
                                                       WICBitmapCacheOnLoad, &bitmap)) &&
             draw_vector(bitmap, src, size, w, h, 0);
        if (ok) {
            uint32_t *data = resize(NULL, (size_t)w * h * 4);
            ok = SUCCEEDED(IWICBitmap_CopyPixels(bitmap, NULL, 4 * w, 4 * w * h, (BYTE *)data));
            if (ok) {
                for (int i = 0; i < w * h; i++) {
                    BYTE *p = (BYTE *)(data + i);
                    int a = p[3];
                    if (a && a < 255)
                        for (int k = 0; k < 3; k++)
                            p[k] = (BYTE)fmin(255, (p[k] * 255 + a / 2) / a);
                }
                *pixels = data;
                *width = w;
                *height = h;
            } else
                free(data);
        }
    }
    if (bitmap)
        IWICBitmap_Release(bitmap);
    IStream_Release(src);
    return ok;
}

/* Direct2D's SVG subset omits text. Convert the short labels in our
   embedded icon sheet to outlines with the local Windows fonts. This
   parser accepts only our resource format, never an imported drawing. */
static bool icon_write(IStream *out, const char *data, size_t n) {
    ULONG written;
    return n <= 1024 * 1024 && SUCCEEDED(out->lpVtbl->Write(out, data, (ULONG)n, &written)) && written == n;
}
static bool icon_caption(HDC dc, IStream *out, const char *tag) {
    char face[32], color0[8], text0[32];
    int weight;
    double x, y, size;
    if (sscanf(tag,
               "<text x=\"%lf\" y=\"%lf\" font-family=\"%31[^\"]\" font-size=\"%lf\" font-weight=\"%d\" "
               "text-anchor=\"middle\" fill=\"%7[^\"]\" stroke=\"none\">%31[^<]",
               &x, &y, face, &size, &weight, color0, text0) != 7 ||
        !isfinite(x + y + size) || fabs(x) > 100 || fabs(y) > 100 || size <= 0 || size > 100 ||
        color0[0] != '#')
        return false;
    wchar_t family[32], label[32];
    wide(family, COUNT(family), face);
    wide(label, COUNT(label), text0);
    HFONT font = CreateFontW(-1024, 0, 0, 0, weight, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_TT_ONLY_PRECIS,
                             CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, DEFAULT_PITCH, family);
    if (!font)
        return false;
    HGDIOBJ old = SelectObject(dc, font);
    bool ok = old && BeginPath(dc) && TextOutW(dc, 0, 0, label, (int)wcslen(label)) && EndPath(dc);
    int count0 = ok ? GetPath(dc, NULL, NULL, 0) : 0;
    ok = count0 > 0 && count0 <= 4096;
    if (ok) {
        POINT *points = malloc((size_t)count0 * sizeof *points);
        BYTE *types = malloc((size_t)count0);
        size_t cap = (size_t)count0 * 32 + 256;
        char *path = malloc(cap);
        ok = points && types && path && GetPath(dc, points, types, count0) == count0;
        if (ok) {
            int header = snprintf(
                path, 256,
                "<path fill=\"%s\" stroke=\"none\" transform=\"translate(%.5f %.5f) scale(%.9f)\" d=\"", color0,
                x, y, size / 1024);
            ok = header > 0 && header < 256;
            size_t n = (size_t)header;
            int curve = 0;
            for (int i = 0; ok && i < count0; i++) {
                int type = types[i] & ~PT_CLOSEFIGURE;
                char cmd = type == PT_MOVETO ? 'M' : type == PT_LINETO ? 'L' : curve ? ' ' : 'C';
                curve = type == PT_BEZIERTO ? (curve + 1) % 3 : 0;
                int added = snprintf(path + n, cap - n, "%c%ld %ld", cmd, points[i].x, points[i].y);
                if (added < 0 || added >= 30) {
                    ok = false;
                    break;
                }
                n += (size_t)added;
                if (types[i] & PT_CLOSEFIGURE)
                    path[n++] = 'Z';
            }
            if (ok && n <= cap - 3) {
                memcpy(path + n, "\"/>", 3);
                ok = icon_write(out, path, n + 3);
            } else
                ok = false;
        }
        free(points);
        free(types);
        free(path);
    }
    AbortPath(dc);
    if (old)
        SelectObject(dc, old);
    DeleteObject(font);
    return ok;
}
static void dark_ink(char *data) {
    static const char *const palette[][2] = {
        {"#3a3f46", "#d9dde2"}, {"#6c737c", "#a6adb5"}, {"#ffffff", "#474b51"}, {"#dde1e6", "#5a6068"},
        {"#c6e6fa", "#4f7894"}, {"#a8cdf4", "#4d7aa8"}, {"#c7c3b8", "#8d8a82"}, {"#334155", "#d9dde2"}};
    for (char *p = strchr(data, '#'); p; p = strchr(p + 1, '#')) {
        for (int i = 0; i < COUNT(palette); i++)
            if (!strncmp(p, palette[i][0], 7) && p[7] == '"') {
                memcpy(p, palette[i][1], 7);
                break;
            }
    }
}
static IStream *icon_markup(const BYTE *data, size_t bytes, bool dark) {
    if (!data || !bytes || bytes > 1024 * 1024)
        return NULL;
    char *copy0 = malloc(bytes + 1);
    if (!copy0)
        return NULL;
    memcpy(copy0, data, bytes);
    copy0[bytes] = 0;
    if (dark)
        dark_ink(copy0);
    IStream *stream = SHCreateMemStream(NULL, 0);
    HDC dc = CreateCompatibleDC(NULL);
    bool ok = stream && dc;
    if (dc) {
        SetTextAlign(dc, TA_CENTER | TA_BASELINE);
        SetBkMode(dc, TRANSPARENT);
    }
    const char *p = copy0, *tag;
    int captions = 0;
    while (ok && (tag = strstr(p, "<text "))) {
        const char *end = strstr(tag, "</text>");
        ok = end && ++captions <= 512 && icon_write(stream, p, (size_t)(tag - p)) &&
             icon_caption(dc, stream, tag);
        if (ok)
            p = end + 7;
    }
    ok = ok && icon_write(stream, p, strlen(p)) &&
         SUCCEEDED(IStream_Seek(stream, (LARGE_INTEGER){0}, STREAM_SEEK_SET, NULL));
    if (dc)
        DeleteDC(dc);
    free(copy0);
    if (!ok && stream) {
        IStream_Release(stream);
        stream = NULL;
    }
    return stream;
}
bool paint_icon_sheet(int n, int px, bool dark, BYTE *icons) {
    if (!icons || n <= 0 || n > 1024 || px < 8 || px > 96)
        return false;
    HRSRC res = FindResourceW(app.instance, MAKEINTRESOURCEW(103), RT_RCDATA);
    HGLOBAL resource = res ? LoadResource(app.instance, res) : NULL;
    if (!resource)
        return false;
    const BYTE *data = LockResource(resource);
    size_t bytes = SizeofResource(app.instance, res);
    enum { columns = 24 };
    int rows = (n + columns - 1) / columns;
    int w = columns * 2 * px, h = rows * 2 * px;
    HRESULT hr = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    IWICImagingFactory *factory = NULL;
    IWICBitmap *bitmap = NULL;
    IStream *src = icon_markup(data, bytes, dark);
    D2D1_SIZE_F size = {columns * 40.f, rows * 40.f};
    bool ok = src &&
              SUCCEEDED(CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                                         &IID_IWICImagingFactory, (void **)&factory)) &&
              SUCCEEDED(IWICImagingFactory_CreateBitmap(factory, w, h, &GUID_WICPixelFormat32bppPBGRA,
                                                        WICBitmapCacheOnLoad, &bitmap)) &&
              draw_vector(bitmap, src, size, w, h, (px & 1) ? -.5f : 0);
    int stride = px * px * 4;
    for (int i = 0; ok && i < n; i++) {
        WICRect box = {i % columns * 2 * px + px / 2, i / columns * 2 * px + px / 2, px, px};
        ok = SUCCEEDED(IWICBitmap_CopyPixels(bitmap, &box, px * 4, stride, icons + (size_t)stride * i));
    }
    if (bitmap)
        IWICBitmap_Release(bitmap);
    if (factory)
        IWICImagingFactory_Release(factory);
    if (src)
        IStream_Release(src);
    if (SUCCEEDED(hr))
        CoUninitialize();
    return ok;
}
