#define COBJMACROS
#include "layout.h"
#include <wincodec.h>
#include <stdarg.h>

/* The same GDI sheet is used for preview, printing and PDF. Only records
   produced by draw_page are accepted. Photos are separate image objects. */
enum { OBJECT_LIMIT = 8192, IMAGE_LIMIT = 2048, MAX_CLIP_DEPTH = 64 };
#define PDF_LIMIT (512LL * 1024 * 1024)
#define PAGE_LIMIT (128u * 1024u * 1024u)
typedef struct {
    uint64_t hash;
    int obj, w, h;
} PdfImage;
typedef struct {
    FILE *file;
    int64_t offsets[OBJECT_LIMIT + 1];
    int n, font, info;
    IWICImagingFactory *factory;
    PdfImage images[IMAGE_LIMIT];
    int nimages;
    SheetStyle style;
} Pdf;
typedef struct {
    COLORREF color;
    double width;
    int style, n;
    DWORD dash[8];
} PdfPen;
typedef struct {
    COLORREF color;
    bool none;
} PdfBrush;
typedef struct {
    int size, angle;
    bool bold, italic, underline;
} PdfFont;
typedef struct {
    int type;
    union {
        PdfBrush brush;
        PdfPen pen;
        PdfFont font;
    };
} PdfObject;
typedef struct {
    V origin, window, extent, viewport, pos;
    PdfPen pen;
    PdfBrush brush;
    PdfFont font;
    COLORREF text, bg;
    UINT align;
    int mode, fill;
    RECT clip;
} PdfState;

/* Compress long drawing streams in 32 KiB blocks. Only the current block
   and a bounded chain of matches are kept, regardless of sheet size. */
enum { BLOCK_BYTES = 32768, HASH_SIZE = 16384 };
typedef struct {
    FILE *out;
    int length_id;
    int64_t start;
    unsigned bits, count, sum1, sum2, size, total;
    bool compressed, failed;
    BYTE buffer[BLOCK_BYTES];
    uint16_t head[HASH_SIZE], prev[BLOCK_BYTES];
} PdfStream;

static void stream_bits(PdfStream *s, unsigned code, unsigned n) {
    s->bits |= code << s->count;
    s->count += n;
    while (s->count >= 8) {
        fputc(s->bits & 255, s->out);
        s->bits >>= 8;
        s->count -= 8;
    }
}
static void huffman(PdfStream *s, unsigned code, unsigned n) {
    unsigned reverse = 0;
    for (unsigned i = 0; i < n; i++) {
        reverse = reverse * 2 + (code & 1);
        code >>= 1;
    }
    stream_bits(s, reverse, n);
}
static void literal(PdfStream *s, unsigned symbol) {
    if (symbol <= 143)
        huffman(s, 48 + symbol, 8);
    else if (symbol <= 255)
        huffman(s, 400 + symbol - 144, 9);
    else if (symbol <= 279)
        huffman(s, symbol - 256, 7);
    else
        huffman(s, 192 + symbol - 280, 8);
}
static void repeat_bytes(PdfStream *s, unsigned length0, unsigned distance) {
    static const unsigned lengths[] = {3,  4,  5,  6,  7,  8,  9,  10, 11,  13,  15,  17,  19,  23, 27,
                                       31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258};
    unsigned k = 0;
    while (k < 28 && length0 >= lengths[k + 1])
        k++;
    literal(s, 257 + k);
    if (k >= 8 && k < 28)
        stream_bits(s, length0 - lengths[k], k / 4 - 1);
    unsigned offset = distance - 1;
    if (offset < 4)
        huffman(s, offset, 5);
    else {
        unsigned extra = 1;
        while ((offset >> extra) >= 4)
            extra++;
        huffman(s, extra * 2 + (offset >> extra), 5);
        stream_bits(s, offset & ((1u << extra) - 1), extra);
    }
}
static unsigned hash_position(PdfStream *s, unsigned pos) {
    const BYTE *b = s->buffer + pos;
    unsigned key = ((b[0] * 251u + b[1]) * 251u + b[2]) & (HASH_SIZE - 1);
    unsigned last = s->head[key];
    s->prev[pos] = (uint16_t)last;
    s->head[key] = (uint16_t)(pos + 1);
    return last;
}
static void deflate_block(PdfStream *s, bool last) {
    const BYTE *data = s->buffer;
    for (unsigned i = 0; i < s->size; i++) {
        s->sum1 += data[i];
        if (s->sum1 >= 65521)
            s->sum1 -= 65521;
        s->sum2 += s->sum1;
        if (s->sum2 >= 65521)
            s->sum2 -= 65521;
    }
    stream_bits(s, last ? 3u : 2u, 3);
    memset(s->head, 0, sizeof s->head);
    unsigned i = 0;
    while (i + 2 < s->size) {
        unsigned match = hash_position(s, i), best = 2, distance = 0;
        unsigned limit = s->size - i > 258 ? 258 : s->size - i;
        for (int attempts = 0; attempts < 12 && match; attempts++) {
            unsigned at0 = match - 1, run = 0;
            if (data[at0 + best] == data[i + best]) {
                while (run < limit && data[at0 + run] == data[i + run])
                    run++;
                if (run > best) {
                    best = run;
                    distance = i - at0;
                    if (best == limit)
                        break;
                }
            }
            match = s->prev[at0];
        }
        if (distance) {
            repeat_bytes(s, best, distance);
            for (unsigned k = 1; k < best && i + k + 2 < s->size; k++)
                hash_position(s, i + k);
            i += best;
        } else
            literal(s, data[i++]);
    }
    while (i < s->size)
        literal(s, data[i++]);
    literal(s, 256);
    if (last) {
        if (s->count)
            stream_bits(s, 0, 8 - s->count);
        fputc(s->sum2 >> 8, s->out);
        fputc(s->sum2 & 255, s->out);
        fputc(s->sum1 >> 8, s->out);
        fputc(s->sum1 & 255, s->out);
    }
    s->size = 0;
}

static void stream_flush(PdfStream *s, bool last) {
    if (s->failed)
        return;
    if (!s->compressed) {
        s->compressed = !last || s->size >= 12288;
        fprintf(s->out, "/Length %d 0 R %s>>\nstream\n", s->length_id,
                s->compressed ? "/Filter /FlateDecode " : "");
        s->start = _ftelli64(s->out);
        if (s->start < 0) {
            s->failed = true;
            return;
        }
        if (s->compressed) {
            fputc(0x78, s->out);
            fputc(0x01, s->out);
            s->sum1 = 1;
        }
    }
    if (s->compressed)
        deflate_block(s, last);
    else if (fwrite(s->buffer, 1, s->size, s->out) != s->size)
        s->failed = true;
    int64_t end = _ftelli64(s->out);
    if (end < s->start || end > PDF_LIMIT || ferror(s->out))
        s->failed = true;
}
static void stream_data(PdfStream *s, const void *data, size_t n) {
    if (n > PAGE_LIMIT - s->total) {
        s->failed = true;
        return;
    }
    s->total += (unsigned)n;
    const BYTE *src = data;
    while (!s->failed && n) {
        if (s->size == BLOCK_BYTES) {
            stream_flush(s, false);
            if (s->failed)
                return;
        }
        unsigned space = BLOCK_BYTES - s->size;
        unsigned chunk = n > space ? space : (unsigned)n;
        memcpy(s->buffer + s->size, src, chunk);
        s->size += chunk;
        src += chunk;
        n -= chunk;
    }
}
static void stream_char(int c, PdfStream *s) {
    BYTE b = (BYTE)c;
    stream_data(s, &b, 1);
}
static void stream_text(const char *text0, PdfStream *s) {
    stream_data(s, text0, strlen(text0));
}
static void stream_format(PdfStream *s, const char *fmt, ...) {
    char text0[512];
    va_list args;
    va_start(args, fmt);
    int n = vsnprintf(text0, sizeof text0, fmt, args);
    va_end(args);
    if (n < 0 || n >= COUNT(text0))
        s->failed = true;
    else
        stream_data(s, text0, (size_t)n);
}

typedef struct {
    Pdf *doc;
    PdfStream stream;
    PdfObject *objects;
    unsigned handles;
    PdfState state, stack[MAX_CLIP_DEPTH];
    int depth, w, h;
    RECT last_clip;
    int strokes;
    bool clipped, scan_images, failed;
    bool referenced[IMAGE_LIMIT];
    int *raster, nraster, next;
    HDC measure;
} PdfPage;
static bool object(Pdf *pdf, int index) {
    if (index < 1 || index > OBJECT_LIMIT || pdf->offsets[index])
        return false;
    int64_t pos = _ftelli64(pdf->file);
    if (pos < 0 || pos > PDF_LIMIT)
        return false;
    pdf->offsets[index] = pos;
    if (pdf->n < index)
        pdf->n = index;
    return fprintf(pdf->file, "%d 0 obj\n", index) > 0;
}
static int next_obj(Pdf *pdf) {
    return object(pdf, pdf->n + 1) ? pdf->n : 0;
}
static bool finish_stream(Pdf *d, PdfStream *s) {
    stream_flush(s, true);
    int64_t bytes = _ftelli64(s->out) - s->start;
    if (s->failed || bytes <= 0 || bytes > PAGE_LIMIT)
        return false;
    fputs("\nendstream\nendobj\n", s->out);
    if (!object(d, s->length_id))
        return false;
    fprintf(s->out, "%lld\nendobj\n", (long long)bytes);
    return !ferror(s->out);
}
static void pdf_string(FILE *f, PdfStream *s, const BYTE *data, int n) {
    char buffer[1024];
    size_t used = 0;
    buffer[used++] = '(';
    for (int i = 0; i < n; i++) {
        BYTE c = data[i];
        if (c == '(' || c == ')' || c == '\\')
            buffer[used++] = '\\';
        if (c < 32 || c > 126) {
            buffer[used++] = '\\';
            buffer[used++] = (char)('0' + (c >> 6));
            buffer[used++] = (char)('0' + ((c >> 3) & 7));
            buffer[used++] = (char)('0' + (c & 7));
        } else
            buffer[used++] = (char)c;
        if (used > sizeof buffer - 5) {
            if (s)
                stream_data(s, buffer, used);
            else
                fwrite(buffer, 1, used, f);
            used = 0;
        }
    }
    buffer[used++] = ')';
    if (s)
        stream_data(s, buffer, used);
    else
        fwrite(buffer, 1, used, f);
}
static void title_string(FILE *f, const char *title) {
    wchar_t w[1024];
    wide(w, COUNT(w), title);
    if (strspn(title, "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ -.,()/\\:_+") ==
            strlen(title) &&
        strlen(title) < 1024)
        pdf_string(f, NULL, (const BYTE *)title, (int)strlen(title));
    else {
        fputs("<FEFF", f);
        for (int i = 0; w[i]; i++)
            fprintf(f, "%04x", w[i]);
        fputc('>', f);
    }
}
static bool finish_pdf(Pdf *d, Json *layout) {
    FILE *f = d->file;
    static const char *faces[] = {"Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique"};
    for (int i = 0; i < COUNT(faces); i++) {
        if (!object(d, d->font + i))
            return false;
        fprintf(f, "<< /Type /Font /Subtype /Type1 /BaseFont /%s /Encoding /WinAnsiEncoding >>\nendobj\n",
                faces[i]);
    }
    if (!object(d, d->info))
        return false;
    Json *block = get(layout, "titleBlock");
    const char *name = text(block, "project");
    fputs("<< /Producer (Open Architect) /Title ", f);
    title_string(f, *name ? name : "Construction Sheets");
    const char *author = *text(block, "designer") ? text(block, "designer") : text(block, "company");
    if (*author) {
        fputs(" /Author ", f);
        title_string(f, author);
    }
    SYSTEMTIME now;
    GetSystemTime(&now);
    fprintf(f, " /CreationDate (D:%04u%02u%02u%02u%02u%02uZ) >>\nendobj\n", now.wYear, now.wMonth, now.wDay,
            now.wHour, now.wMinute, now.wSecond);
    int64_t xref = _ftelli64(f);
    if (xref < 0 || xref > PDF_LIMIT)
        return false;
    fprintf(f, "xref\n0 %d\n0000000000 65535 f\r\n", d->n + 1);
    for (int i = 1; i <= d->n; i++) {
        if (d->offsets[i] <= 0)
            return false;
        fprintf(f, "%010lld 00000 n\r\n", (long long)d->offsets[i]);
    }
    fprintf(f, "trailer\n<< /Size %d /Root 1 0 R /Info %d 0 R >>\nstartxref\n%lld\n%%%%EOF\n", d->n + 1,
            d->info, (long long)xref);
    return !ferror(f);
}
static void rgb(PdfStream *f, COLORREF c, bool stroke) {
    const char *op = stroke ? "RG" : "rg";
    if (!c)
        stream_format(f, "0 0 0 %s\n", op);
    else if (c == RGB(255, 255, 255))
        stream_format(f, "1 1 1 %s\n", op);
    else
        stream_format(f, "%.4f %.4f %.4f %s\n", GetRValue(c) / 255., GetGValue(c) / 255., GetBValue(c) / 255.,
                      op);
}
static V point_pdf(PdfState *s, double x, double y) {
    return v(s->origin.x + (x - s->window.x) * s->viewport.x / s->extent.x,
             s->origin.y + (y - s->window.y) * s->viewport.y / s->extent.y);
}
static RECT clip_rect(PdfState *s, RECTL r) {
    V lo = point_pdf(s, r.left, r.top), hi = point_pdf(s, r.right, r.bottom);
    return (RECT){(LONG)round(lo.x), (LONG)round(lo.y), (LONG)round(hi.x), (LONG)round(hi.y)};
}
static void flush_lines(PdfPage *p) {
    if (p->strokes) {
        stream_text("S\n", &p->stream);
        p->strokes = 0;
    }
}
static bool clipping(PdfPage *p) {
    RECT r = p->state.clip;
    if (IsRectEmpty(&r))
        return false;
    if (!p->clipped || !EqualRect(&r, &p->last_clip)) {
        flush_lines(p);
        if (p->clipped)
            stream_text("Q\n", &p->stream);
        stream_format(&p->stream, "q %ld %ld %ld %ld re W n\n", r.left, r.top, r.right - r.left,
                      r.bottom - r.top);
        p->last_clip = r;
        p->clipped = true;
    }
    return true;
}
static void pen_style(PdfPage *p) {
    PdfPen pen = p->state.pen;
    PdfStream *f = &p->stream;
    rgb(f, pen.color, true);
    double width = p->doc->style.fine ? fmin(pen.width, .13 * SHEET_DPI / 25.4) : pen.width;
    stream_format(f, "%.3f w ", fmax(.35, width));
    switch (pen.style) {
    case PS_DASH:
        stream_text("[6 4] 0 d\n", f);
        break;
    case PS_DOT:
        stream_text("[1 3] 0 d\n", f);
        break;
    case PS_DASHDOT:
        stream_text("[6 3 1 3] 0 d\n", f);
        break;
    case PS_DASHDOTDOT:
        stream_text("[6 3 1 3 1 3] 0 d\n", f);
        break;
    case PS_USERSTYLE:
        stream_char('[', f);
        for (int k = 0; k < pen.n; k++)
            stream_format(f, "%lu ", pen.dash[k] ? pen.dash[k] : 1);
        stream_text("] 0 d\n", f);
        break;
    default:
        stream_text("[] 0 d\n", f);
    }
}
static bool begin_shape(PdfPage *p, bool closed) {
    flush_lines(p);
    if (!clipping(p))
        return false;
    bool fill = closed && !p->state.brush.none, stroke = p->state.pen.style != PS_NULL;
    if (stroke)
        pen_style(p);
    if (fill)
        rgb(&p->stream, p->state.brush.color, false);
    return stroke || fill;
}
static void end_shape(PdfPage *p, bool closed) {
    bool fill = closed && !p->state.brush.none, stroke = p->state.pen.style != PS_NULL;
    if (closed)
        stream_text("h ", &p->stream);
    stream_text(fill ? (stroke ? "B" : "f") : "S", &p->stream);
    if (fill && p->state.fill != WINDING)
        stream_char('*', &p->stream);
    stream_char('\n', &p->stream);
}
static void line_to(PdfPage *p, POINTL pt) {
    PdfState *s = &p->state;
    V end = point_pdf(s, pt.x, pt.y);
    if (s->pen.style != PS_NULL && clipping(p)) {
        if (!p->strokes)
            pen_style(p);
        stream_format(&p->stream, "%.0f %.0f m %.0f %.0f l\n", s->pos.x, s->pos.y, end.x, end.y);
        if (++p->strokes >= 512)
            flush_lines(p);
    }
    s->pos = end;
}
static void rectangle_pdf(PdfPage *p, RECTL r, bool ellipse) {
    if (!begin_shape(p, true))
        return;
    V a = point_pdf(&p->state, r.left, r.top), b = point_pdf(&p->state, r.right, r.bottom);
    if (!ellipse)
        stream_format(&p->stream, "%.0f %.0f %.0f %.0f re ", a.x, a.y, b.x - a.x, b.y - a.y);
    else {
        V c = mul(add(a, b), .5), radius = mul(sub(b, a), .5);
        V axis = {radius.x, 0}, tangent = {0, radius.y};
        stream_format(&p->stream, "%.3f %.3f m\n", b.x, c.y);
        for (int i = 0; i < 4; i++) {
            V p1 = add(c, add(axis, mul(tangent, .55228475))), p2 = add(c, add(tangent, mul(axis, .55228475))),
              end = add(c, tangent);
            stream_format(&p->stream, "%.3f %.3f %.3f %.3f %.3f %.3f c\n", p1.x, p1.y, p2.x, p2.y, end.x,
                          end.y);
            V next = mul(axis, -1);
            axis = tangent;
            tangent = next;
        }
    }
    end_shape(p, true);
}
static void poly_pdf(PdfPage *p, const ENHMETARECORD *rec) {
    bool short_points = rec->iType >= EMR_POLYBEZIER16;
    DWORD kind = short_points ? rec->iType - EMR_POLYBEZIER16 + EMR_POLYBEZIER : rec->iType;
    bool closed = kind == EMR_POLYGON, curve = kind == EMR_POLYBEZIER || kind == EMR_POLYBEZIERTO;
    bool to = kind == EMR_POLYLINETO || kind == EMR_POLYBEZIERTO;
    const EMRPOLYLINE *large = (const EMRPOLYLINE *)rec;
    const EMRPOLYLINE16 *compact = (const EMRPOLYLINE16 *)rec;
    if (!begin_shape(p, closed))
        return;
    if (to)
        stream_format(&p->stream, "%.0f %.0f m ", p->state.pos.x, p->state.pos.y);
    for (DWORD i = 0; i < large->cptl; i++) {
        V pt = short_points ? point_pdf(&p->state, compact->apts[i].x, compact->apts[i].y)
                            : point_pdf(&p->state, large->aptl[i].x, large->aptl[i].y);
        stream_format(&p->stream, "%.0f %.0f ", pt.x, pt.y);
        if (!i && !to)
            stream_text("m ", &p->stream);
        else if (!curve)
            stream_text("l ", &p->stream);
        else if ((i + to) % 3 == 0)
            stream_text("c ", &p->stream);
        if (to)
            p->state.pos = pt;
    }
    end_shape(p, closed);
}

/* Advance widths of the standard PDF fonts, in thousandths of an em. */
static const int widths[2][95] = {
    {
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333,  278, 278, 556, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
        611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667,  611, 722, 667, 944, 667,
        667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278,  556, 556, 222, 222, 500,
        222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,  500, 334, 260, 334, 584,
    },
    {
        278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
        611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
        667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
        278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
    }};

static int advance(BYTE c, bool bold) {
    if (c >= 32 && c <= 126)
        return widths[bold][c - 32];
    switch (c) {
    case 0x85:
    case 0x97:
    case 0x99:
        return 1000;
    case 0x91:
    case 0x92:
        return bold ? 278 : 222;
    case 0x93:
    case 0x94:
        return bold ? 500 : 333;
    case 0x95:
        return 350;
    case 0xa0:
    case 0xb7:
        return 278;
    case 0xa9:
    case 0xae:
        return 737;
    case 0xb0:
        return 400;
    case 0xb5:
        return bold ? 611 : 556;
    case 0xb1:
    case 0xd7:
    case 0xf7:
        return 584;
    case 0xb2:
    case 0xb3:
        return 333;
    case 0xbc:
    case 0xbd:
    case 0xbe:
        return 834;
    default:
        return c >= 0xc0 && c <= 0xde ? 722 : c >= 0xdf && bold ? 611 : 556;
    }
}
static BYTE win_char(wchar_t c, bool *unicode) {
    switch (c) {
    case 0x2032:
        return '\'';
    case 0x2033:
        return '"';
    case 0x2212:
    case 0x2010:
    case 0x2011:
        return '-';
    case 9:
    case 0x2009:
    case 0x202f:
        return ' ';
    }
    if (c < 0x80)
        return (BYTE)c;
    BOOL fallback = FALSE;
    char x = '?';
    int ok = WideCharToMultiByte(1252, WC_NO_BEST_FIT_CHARS, &c, 1, &x, 1, "?", &fallback);
    if (!ok || fallback)
        *unicode = true;
    return (BYTE)x;
}

/* Use the PDF type widths to size columns before preview, printing or export.
   Reserve a full em for characters drawn by the Unicode outline path. */
int paper_advance(wchar_t c, bool bold) {
    bool unicode = false;
    BYTE code = win_char(c, &unicode);
    return unicode ? 1000 : advance(code, bold);
}
double paper_text_width(const char *s, bool bold, bool upper) {
    if (!s || !*s)
        return 0;
    wchar_t local[256];
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, local, COUNT(local));
    wchar_t *w = local;
    if (!n) {
        n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
        if (!n || n > 65537)
            return 360;
        w = resize(NULL, (size_t)n * sizeof(*w));
        n = MultiByteToWideChar(CP_UTF8, 0, s, -1, w, n);
    }
    if (upper && n > 1)
        CharUpperBuffW(w, (DWORD)n - 1);
    int width = 0;
    for (int i = 0; i + 1 < n; i++) {
        width += paper_advance(w[i], bold);
        if (w[i] >= 0xd800 && w[i] <= 0xdbff && w[i + 1] >= 0xdc00 && w[i + 1] <= 0xdfff)
            i++;
    }
    if (w != local)
        free(w);
    return width / 1000.;
}

/* When the standard fonts do not cover a label, keep the original UTF-16
   value as ActualText and draw its native outlines in the same text frame. */
static bool outline_label(PdfPage *p, const wchar_t *s, int n, double width, double size, bool glyphs) {
    PdfFont style = p->state.font;
    HDC dc = p->measure;
    HFONT font = CreateFontW(-256, 0, 0, 0, style.bold ? FW_BOLD : FW_NORMAL, style.italic, 0, 0,
                             DEFAULT_CHARSET, OUT_TT_PRECIS, 0, ANTIALIASED_QUALITY, 0, L"Segoe UI");
    HGDIOBJ old = font ? SelectObject(dc, font) : NULL;
    if (!old) {
        if (font)
            DeleteObject(font);
        return false;
    }
    SetTextAlign(dc, TA_BASELINE | TA_LEFT);
    SetBkMode(dc, TRANSPARENT);
    SIZE ext = {0};
    bool ok =
        glyphs ? GetTextExtentPointI(dc, (WORD *)s, n, &ext) != 0 : GetTextExtentPoint32W(dc, s, n, &ext) != 0;
    ok = ok && ext.cx > 0 && BeginPath(dc) &&
         ExtTextOutW(dc, 0, 0, glyphs ? ETO_GLYPH_INDEX : 0, NULL, s, n, NULL) && EndPath(dc);
    int np = ok ? GetPath(dc, NULL, NULL, 0) : 0;
    ok = np > 0 && np < 1000000;
    POINT *points = ok ? calloc((size_t)np, sizeof *points) : NULL;
    BYTE *types = ok ? calloc((size_t)np, 1) : NULL;
    ok = points && types && GetPath(dc, points, types, np) == np;
    if (ok) {
        PdfStream *f = &p->stream;
        stream_format(f, "q %.8f 0 0 %.8f 0 0 cm\n", width / ext.cx, size / 256.);
        for (int i = 0; i < np; i++) {
            int kind = types[i] & ~PT_CLOSEFIGURE;
            if (kind == PT_BEZIERTO && i + 2 < np) {
                for (int j = 0; j < 3; j++)
                    stream_format(f, "%ld %ld ", points[i + j].x, points[i + j].y);
                stream_text("c\n", f);
                i += 2;
            } else
                stream_format(f, "%ld %ld %c\n", points[i].x, points[i].y, kind == PT_MOVETO ? 'm' : 'l');
            if (types[i] & PT_CLOSEFIGURE)
                stream_text("h\n", f);
        }
        stream_text("f Q\n", f);
    }
    free(types);
    free(points);
    AbortPath(dc);
    SelectObject(dc, old);
    DeleteObject(font);
    return ok;
}
static bool text_pdf(PdfPage *p, const EMREXTTEXTOUTW *r) {
    PdfState *s = &p->state;
    const EMRTEXT *t = &r->emrtext;
    if (!t->nChars || !clipping(p))
        return true;
    if (t->nChars > 65535 || t->offString + t->nChars * 2 > r->emr.nSize)
        return false;
    int n = (int)t->nChars;
    const wchar_t *w = (const wchar_t *)((const BYTE *)r + t->offString);
    const LONG *dx = t->offDx && (t->offDx + t->nChars * 4) <= r->emr.nSize
                         ? (const LONG *)((const BYTE *)r + t->offDx)
                         : NULL;
    BYTE *buf = malloc((size_t)n);
    if (!buf)
        return false;
    bool glyphs = (t->fOptions & ETO_GLYPH_INDEX) != 0, unicode = glyphs;
    double width = 0, advance0 = 0;
    for (int i = 0; i < n; i++) {
        buf[i] = glyphs ? '?' : win_char(w[i], &unicode);
        advance0 += advance(buf[i], s->font.bold);
        if (dx)
            width += dx[i];
    }
    double size = clamp(s->font.size, 1, 10000) * fabs(s->viewport.y / s->extent.y);
    double normal = size * advance0 / 1000.;
    width = width > 0 ? width * fabs(s->viewport.x / s->extent.x) : normal;
    double angle = -s->font.angle * (PI / 1800.), c = cos(angle), sn = sin(angle);
    V pos = point_pdf(s, t->ptlReference.x, t->ptlReference.y);
    UINT horizontal = s->align & TA_CENTER, vertical = s->align & TA_BASELINE;
    double x = horizontal == TA_CENTER ? -width * .5 : horizontal == TA_RIGHT ? -width : 0;
    double y = vertical == TA_BASELINE ? 0 : vertical == TA_BOTTOM ? -.24 * size : 1.04 * size;
    pos = add(pos, v(x * c - y * sn, x * sn + y * c));
    PdfStream *f = &p->stream;
    stream_text("q\n", f);
    if (t->fOptions & ETO_CLIPPED) {
        RECT clip = clip_rect(s, t->rcl);
        stream_format(f, "%ld %ld %ld %ld re W n\n", clip.left, clip.top, clip.right - clip.left,
                      clip.bottom - clip.top);
    }
    stream_format(f, "%.7f %.7f %.7f %.7f %.3f %.3f cm\n", c, sn, -sn, c, pos.x, pos.y);
    if (s->mode == OPAQUE) {
        rgb(f, s->bg, false);
        stream_format(f, "0 %.3f %.3f %.3f re f\n", -size * 1.04, width, size * 1.31);
    }
    rgb(f, s->text, false);
    if (unicode && !glyphs) {
        stream_text("/Span << /ActualText <FEFF", f);
        for (int i = 0; i < n; i++)
            stream_format(f, "%04X", w[i]);
        stream_text("> >> BDC\n", f);
    }
    bool outlined = unicode && outline_label(p, w, n, width, size, glyphs);
    if (!glyphs || !outlined) {
        int font = 1 + s->font.bold + 2 * s->font.italic;
        stream_format(f, "BT /F%d %.3f Tf %.6f 0 0 -1 0 0 Tm %d Tr ", font, size, width / fmax(.01, normal),
                      outlined ? 3 : 0);
        pdf_string(NULL, f, buf, n);
        stream_text(" Tj ET\n", f);
    }
    if (unicode && !glyphs)
        stream_text("EMC\n", f);
    if (s->font.underline)
        stream_format(f, "0 %.3f %.3f %.3f re f\n", size * .12, width, size * .055);
    stream_text("Q\n", f);
    free(buf);
    return true;
}

IStream *bitmap_png(IWICImagingFactory *factory, BYTE *pixels, UINT w, UINT h, bool alpha);
static bool image_stream(FILE *f, const BYTE *png, size_t bytes, int w, int h, int mask) {
    if (bytes < 33 || png[24] != 8 || png[25] != 2 || png[28] != 0)
        return false;
    size_t payload = 0;
    for (int pass = 0; pass < 2; pass++) {
        if (pass) {
            fprintf(f,
                    "<< /Type /XObject /Subtype /Image /Width %d /Height %d /ColorSpace /DeviceRGB "
                    "/BitsPerComponent 8 ",
                    w, h);
            if (mask)
                fprintf(f, "/SMask %d 0 R ", mask);
            fprintf(f,
                    "/Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns %d /Colors 3 "
                    "/BitsPerComponent 8 >> /Length %zu >>\nstream\n",
                    w, payload);
        }
        for (size_t pos = 8; pos + 12 <= bytes;) {
            const BYTE *q = png + pos;
            size_t size = (size_t)q[0] << 24 | (size_t)q[1] << 16 | (size_t)q[2] << 8 | q[3];
            if (size > bytes - pos - 12)
                return false;
            if (!memcmp(q + 4, "IDAT", 4)) {
                if (!pass)
                    payload += size;
                else if (fwrite(q + 8, 1, size, f) != size)
                    return false;
            }
            pos += size + 12;
        }
    }
    fputs("\nendstream\nendobj\n", f);
    return payload && !ferror(f) && _ftelli64(f) < PDF_LIMIT;
}
static int embed_image(Pdf *d, BYTE *pixels, int w, int h, bool alpha) {
    size_t bytes = (size_t)w * h;
    uint64_t hash = UINT64_C(14695981039346656037);
    for (size_t i = 0; i < 4 * bytes; i++)
        hash = (hash ^ pixels[i]) * UINT64_C(1099511628211);
    for (int i = 0; i < d->nimages; i++) {
        PdfImage *im = d->images + i;
        if (im->hash == hash && im->w == w && im->h == h)
            return i;
    }
    if (d->nimages >= IMAGE_LIMIT)
        return -1;
    int mask = 0;
    if (alpha) {
        mask = next_obj(d);
        if (!mask || mask >= OBJECT_LIMIT)
            return -1;
        PdfStream *s = calloc(1, sizeof *s);
        if (!s)
            return -1;
        s->out = d->file;
        s->length_id = mask + 1;
        fprintf(d->file,
                "<< /Type /XObject /Subtype /Image /Width %d /Height %d /ColorSpace /DeviceGray "
                "/BitsPerComponent 8 ",
                w, h);
        BYTE part[4096];
        for (size_t i = 0; !s->failed && i < bytes;) {
            size_t n = bytes - i < sizeof part ? bytes - i : sizeof part;
            for (size_t j = 0; j < n; j++)
                part[j] = pixels[4 * (i + j) + 3];
            stream_data(s, part, n);
            i += n;
        }
        bool ok = finish_stream(d, s);
        free(s);
        if (!ok)
            return -1;
    }
    int obj = next_obj(d);
    if (!obj)
        return -1;
    IStream *s = bitmap_png(d->factory, pixels, (UINT)w, (UINT)h, false);
    STATSTG stat = {0};
    HGLOBAL memory = NULL;
    bool ok =
        s && SUCCEEDED(IStream_Stat(s, &stat, STATFLAG_NONAME)) && SUCCEEDED(GetHGlobalFromStream(s, &memory));
    BYTE *data = ok ? GlobalLock(memory) : NULL;
    if (data) {
        ok = image_stream(d->file, data, (size_t)stat.cbSize.QuadPart, w, h, mask);
        GlobalUnlock(memory);
    } else
        ok = false;
    if (s)
        IStream_Release(s);
    if (!ok)
        return -1;
    d->images[d->nimages] = (PdfImage){hash, obj, w, h};
    return d->nimages++;
}
static bool bitmap_record(PdfPage *p, const ENHMETARECORD *rec) {
    bool alpha = rec->iType == EMR_ALPHABLEND;
    const EMRALPHABLEND *a = (const EMRALPHABLEND *)rec;
    const EMRSTRETCHDIBITS *b = (const EMRSTRETCHDIBITS *)rec;
    if (!p->scan_images) {
        if (p->next >= p->nraster)
            return false;
        int index = p->raster[p->next++];
        if (!clipping(p))
            return true;
        V from = point_pdf(&p->state, a->xDest, a->yDest);
        V to = point_pdf(&p->state, a->xDest + (alpha ? a->cxDest : b->cxDest),
                         a->yDest + (alpha ? a->cyDest : b->cyDest));
        stream_format(&p->stream, "q %.2f 0 0 %.2f %.2f %.2f cm /Im%d Do Q\n", to.x - from.x, from.y - to.y,
                      from.x, to.y, index + 1);
        return true;
    }
    DWORD info = alpha ? a->offBmiSrc : b->offBmiSrc, bits = alpha ? a->offBitsSrc : b->offBitsSrc;
    if (info + sizeof(BITMAPINFOHEADER) > rec->nSize || bits >= rec->nSize || p->nraster >= MAX_SHEET_ITEMS * 2)
        return false;
    const BITMAPINFOHEADER *bi = (const BITMAPINFOHEADER *)((const BYTE *)rec + info);
    int w = bi->biWidth, h = abs(bi->biHeight);
    if (w <= 0 || h <= 0 || w > 8192 || h > 8192 || (bi->biBitCount != 32 && bi->biBitCount != 24))
        return false;
    int bpp = bi->biBitCount / 8, stride = (w * bpp + 3) & ~3;
    if ((size_t)stride * h + bits > rec->nSize)
        return false;
    BYTE *pixels = malloc((size_t)w * h * 4);
    if (!pixels)
        return false;
    bool transparent = false;
    for (int y = 0; y < h; y++) {
        const BYTE *src = (const BYTE *)rec + bits + stride * (bi->biHeight < 0 ? y : h - y - 1);
        BYTE *dst = pixels + (size_t)y * w * 4;
        for (int x = 0; x < w; x++, src += bpp, dst += 4) {
            int opacity = alpha && bpp == 4 ? src[3] : 255;
            if (opacity != 255)
                transparent = true;
            for (int j = 0; j < 3; j++)
                dst[j] = opacity ? (BYTE)clamp((src[j] * 255 + opacity / 2) / opacity, 0, 255) : 0;
            dst[3] = (BYTE)opacity;
        }
    }
    int index = embed_image(p->doc, pixels, w, h, transparent);
    free(pixels);
    if (index < 0)
        return false;
    p->raster[p->nraster++] = index;
    p->referenced[index] = true;
    return true;
}

static bool object_record(PdfPage *p, const ENHMETARECORD *rec) {
    PdfState *s = &p->state;
    DWORD key = rec->dParm[0];
    if (rec->iType == EMR_SELECTOBJECT && (key & 0x80000000u)) {
        DWORD stock = key & 0x7fffffffu;
        if (stock <= NULL_BRUSH || stock == DC_BRUSH) {
            BYTE shade = stock == BLACK_BRUSH    ? 0
                         : stock == DKGRAY_BRUSH ? 64
                         : stock == GRAY_BRUSH   ? 128
                         : stock == LTGRAY_BRUSH ? 192
                                                 : 255;
            s->brush = (PdfBrush){RGB(shade, shade, shade), stock == NULL_BRUSH};
        } else if (stock <= NULL_PEN || stock == DC_PEN)
            s->pen = (PdfPen){stock == WHITE_PEN ? RGB(255, 255, 255) : 0, 1,
                              stock == NULL_PEN ? PS_NULL : PS_SOLID};
        else
            s->font = (PdfFont){12};
        return true;
    }
    if (key >= p->handles)
        return false;
    PdfObject *o = p->objects + key;
    switch (rec->iType) {
    case EMR_CREATEPEN: {
        const LOGPEN *pen = &((const EMRCREATEPEN *)rec)->lopn;
        o->type = OBJ_PEN;
        o->pen = (PdfPen){pen->lopnColor, fmax(.4, pen->lopnWidth.x), pen->lopnStyle & PS_STYLE_MASK};
        break;
    }
    case EMR_EXTCREATEPEN: {
        const EXTLOGPEN32 *pen = &((const EMREXTCREATEPEN *)rec)->elp;
        o->type = OBJ_PEN;
        o->pen = (PdfPen){pen->elpColor, pen->elpWidth, pen->elpPenStyle & PS_STYLE_MASK};
        if (pen->elpNumEntries > COUNT(o->pen.dash))
            return false;
        o->pen.n = (int)pen->elpNumEntries;
        for (int i = 0; i < o->pen.n; i++)
            o->pen.dash[i] = pen->elpStyleEntry[i];
        break;
    }
    case EMR_CREATEBRUSHINDIRECT: {
        const LOGBRUSH32 *brush = &((const EMRCREATEBRUSHINDIRECT *)rec)->lb;
        o->type = OBJ_BRUSH;
        o->brush = (PdfBrush){brush->lbColor, brush->lbStyle == BS_NULL};
        break;
    }
    case EMR_EXTCREATEFONTINDIRECTW: {
        const LOGFONTW *font = &((const EMREXTCREATEFONTINDIRECTW *)rec)->elfw.elfLogFont;
        o->type = OBJ_FONT;
        o->font = (PdfFont){abs(font->lfHeight), font->lfEscapement, font->lfWeight >= FW_SEMIBOLD,
                            font->lfItalic != 0, font->lfUnderline != 0};
        break;
    }
    case EMR_SELECTOBJECT:
        if (o->type == OBJ_PEN)
            s->pen = o->pen;
        else if (o->type == OBJ_BRUSH)
            s->brush = o->brush;
        else if (o->type == OBJ_FONT)
            s->font = o->font;
        else
            return false;
        break;
    case EMR_DELETEOBJECT:
        o->type = 0;
        break;
    }
    return true;
}
static bool translate_record(PdfPage *p, const ENHMETARECORD *rec) {
    PdfState *s = &p->state;
    if (p->scan_images)
        return rec->iType == EMR_STRETCHDIBITS || rec->iType == EMR_ALPHABLEND ? bitmap_record(p, rec) : true;
    if (rec->iType != EMR_LINETO && rec->iType != EMR_MOVETOEX)
        flush_lines(p);
    switch (rec->iType) {
    case EMR_HEADER:
    case EMR_EOF:
    case EMR_SETSTRETCHBLTMODE:
    case EMR_SETBRUSHORGEX:
    case EMR_GDICOMMENT:
    case EMR_SETROP2:
    case EMR_SETMITERLIMIT:
    case EMR_SETMAPPERFLAGS:
        return true;
    case EMR_SAVEDC:
        if (p->depth >= MAX_CLIP_DEPTH)
            return false;
        p->stack[p->depth++] = *s;
        break;
    case EMR_RESTOREDC: {
        int n = (int)rec->dParm[0];
        if (n >= 0 || n < -p->depth)
            return false;
        p->depth += n;
        *s = p->stack[p->depth];
        break;
    }
    case EMR_CREATEPEN:
    case EMR_EXTCREATEPEN:
    case EMR_CREATEBRUSHINDIRECT:
    case EMR_EXTCREATEFONTINDIRECTW:
    case EMR_SELECTOBJECT:
    case EMR_DELETEOBJECT:
        return object_record(p, rec);
    case EMR_SETMAPMODE:
        return rec->dParm[0] == MM_ANISOTROPIC || rec->dParm[0] == MM_TEXT;
    case EMR_SETWINDOWORGEX:
    case EMR_SETVIEWPORTORGEX:
    case EMR_SETWINDOWEXTEX:
    case EMR_SETVIEWPORTEXTEX: {
        V value = v((LONG)rec->dParm[0], (LONG)rec->dParm[1]);
        if (rec->iType == EMR_SETWINDOWORGEX)
            s->window = value;
        else if (rec->iType == EMR_SETVIEWPORTORGEX)
            s->origin = value;
        else if (!value.x || !value.y)
            return false;
        else if (rec->iType == EMR_SETWINDOWEXTEX)
            s->extent = value;
        else
            s->viewport = value;
        break;
    }
    case EMR_INTERSECTCLIPRECT: {
        RECT r = clip_rect(s, ((const EMRINTERSECTCLIPRECT *)rec)->rclClip);
        IntersectRect(&s->clip, &s->clip, &r);
        break;
    }
    case EMR_EXTSELECTCLIPRGN: {
        const EMREXTSELECTCLIPRGN *r = (const EMREXTSELECTCLIPRGN *)rec;
        if (r->iMode != RGN_COPY && r->iMode != RGN_AND)
            return false;
        RECT box = {0, 0, p->w, p->h};
        if (r->cbRgnData) {
            const RGNDATAHEADER *header = (const RGNDATAHEADER *)r->RgnData;
            if (header->nCount > 1)
                return false;
            box = header->rcBound;
        }
        if (r->iMode == RGN_COPY)
            s->clip = box;
        else
            IntersectRect(&s->clip, &s->clip, &box);
        break;
    }
    case EMR_SETPOLYFILLMODE:
        s->fill = (int)rec->dParm[0];
        break;
    case EMR_SETBKMODE:
        s->mode = (int)rec->dParm[0];
        break;
    case EMR_SETTEXTALIGN:
        s->align = rec->dParm[0];
        break;
    case EMR_SETTEXTCOLOR:
        s->text = rec->dParm[0];
        break;
    case EMR_SETBKCOLOR:
        s->bg = rec->dParm[0];
        break;
    case EMR_EXTTEXTOUTW:
        return text_pdf(p, (const EMREXTTEXTOUTW *)rec);
    case EMR_RECTANGLE:
    case EMR_ELLIPSE:
        rectangle_pdf(p, ((const EMRRECTANGLE *)rec)->rclBox, rec->iType == EMR_ELLIPSE);
        break;
    case EMR_MOVETOEX:
        s->pos = point_pdf(s, (LONG)rec->dParm[0], (LONG)rec->dParm[1]);
        break;
    case EMR_LINETO:
        line_to(p, ((const EMRLINETO *)rec)->ptl);
        break;
    case EMR_POLYGON:
    case EMR_POLYLINE:
    case EMR_POLYLINETO:
    case EMR_POLYBEZIER:
    case EMR_POLYBEZIERTO:
    case EMR_POLYGON16:
    case EMR_POLYLINE16:
    case EMR_POLYLINETO16:
    case EMR_POLYBEZIER16:
    case EMR_POLYBEZIERTO16:
        poly_pdf(p, rec);
        break;
    case EMR_BITBLT: {
        const EMRBITBLT *r = (const EMRBITBLT *)rec;
        if (r->dwRop != PATCOPY && r->dwRop != WHITENESS && r->dwRop != BLACKNESS)
            return false;
        if (clipping(p)) {
            V a = point_pdf(s, r->xDest, r->yDest),
              b = point_pdf(s, r->xDest + r->cxDest, r->yDest + r->cyDest);
            rgb(&p->stream,
                r->dwRop == WHITENESS   ? RGB(255, 255, 255)
                : r->dwRop == BLACKNESS ? 0
                                        : s->brush.color,
                false);
            stream_format(&p->stream, "%.0f %.0f %.0f %.0f re f\n", a.x, a.y, b.x - a.x, b.y - a.y);
        }
        break;
    }
    case EMR_STRETCHDIBITS:
    case EMR_ALPHABLEND:
        return bitmap_record(p, rec);
    default:
        return false;
    }
    return true;
}
static int CALLBACK write_record(HDC dc, HANDLETABLE *table, const ENHMETARECORD *rec, int handles,
                                 LPARAM user) {
    (void)dc;
    (void)table;
    (void)handles;
    PdfPage *p = (PdfPage *)user;
    if (!translate_record(p, rec) || p->stream.failed || ferror(p->doc->file)) {
        p->failed = true;
        return 0;
    }
    return 1;
}
static bool write_page(PdfPage *p, HENHMETAFILE emf, int index, PaperFrame b) {
    Pdf *d = p->doc;
    FILE *f = d->file;
    int resources = d->n + 1, contents = resources + 1, length_id = resources + 2;
    double width = b.w * 72, height = b.h * 72;
    if (!object(d, index + 3))
        return false;
    fprintf(f,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %.5f %.5f] /Resources %d 0 R /Contents %d 0 R "
            ">>\nendobj\n",
            width, height, resources, contents);
    d->n = length_id;
    p->scan_images = true;
    if (!EnumEnhMetaFile(NULL, emf, write_record, p, NULL) || p->failed)
        return false;
    if (!object(d, resources))
        return false;
    fputs("<< /Font << ", f);
    for (int i = 0; i < 4; i++)
        fprintf(f, "/F%d %d 0 R ", i + 1, d->font + i);
    fputs(">> ", f);
    if (p->nraster) {
        fputs("/XObject << ", f);
        for (int i = 0; i < d->nimages; i++)
            if (p->referenced[i])
                fprintf(f, "/Im%d %d 0 R ", i + 1, d->images[i].obj);
        fputs(">> ", f);
    }
    fputs(">>\nendobj\n", f);
    if (!object(d, contents))
        return false;
    fputs("<< ", f);
    PdfStream *content = &p->stream;
    content->length_id = length_id;
    stream_format(content, "q %.9f 0 0 %.9f 0 %.5f cm 1 j 1 J\n", width / p->w, -height / p->h, height);
    p->scan_images = false;
    if (!output_records(NULL, emf, NULL, d->style, write_record, p) || p->failed || p->next != p->nraster)
        return false;
    flush_lines(p);
    if (p->clipped)
        stream_text("Q\n", content);
    stream_char('Q', content);
    return finish_stream(d, content);
}
static bool record_page(Pdf *d, Json *layout, Json *s, int index) {
    if (!s || !get(s, "items") || get(s, "items")->kind != ARRAY || count(get(s, "items")) > MAX_SHEET_ITEMS)
        return false;
    PaperFrame b = sheet_frame(layout, s);
    int w = (int)round(b.w * SHEET_DPI), h = (int)round(b.h * SHEET_DPI);
    HDC dc = CreateEnhMetaFileW(NULL, NULL, NULL, NULL);
    if (!dc)
        return false;
    bool ok = draw_page(dc, layout, s, (RECT){0, 0, w, h}, NULL);
    HENHMETAFILE emf = CloseEnhMetaFile(dc);
    if (!emf)
        return false;
    ENHMETAHEADER header = {0};
    ok = ok && GetEnhMetaFileHeader(emf, sizeof header, &header) && header.nBytes < PAGE_LIMIT;
    if (ok) {
        PdfPage *p = calloc(1, sizeof *p);
        if (p) {
            p->w = w;
            p->h = h;
            p->doc = d;
            p->stream.out = d->file;
            p->handles = header.nHandles;
            p->objects = calloc(p->handles, sizeof *p->objects);
            p->raster = calloc(MAX_SHEET_ITEMS * 2, sizeof *p->raster);
            p->measure = CreateCompatibleDC(NULL);
            p->state = (PdfState){.extent = {1, 1},
                                  .viewport = {1, 1},
                                  .pen = {0, 1, PS_SOLID},
                                  .brush = {RGB(255, 255, 255)},
                                  .font = {12},
                                  .bg = RGB(255, 255, 255),
                                  .mode = OPAQUE,
                                  .fill = ALTERNATE,
                                  .clip = {0, 0, w, h}};
            ok = p->objects && p->raster && p->measure && write_page(p, emf, index, b);
            if (p->measure)
                DeleteDC(p->measure);
            free(p->raster);
            free(p->objects);
            free(p);
        } else
            ok = false;
    }
    DeleteEnhMetaFile(emf);
    return ok;
}
bool write_layout_pdf(FILE *f, Json *layout, const int *order, int n) {
    return write_styled_pdf(f, layout, order, n, (SheetStyle){0});
}
bool write_styled_pdf(FILE *f, Json *layout, const int *order, int n, SheetStyle style) {
    Json *a = get(layout, "sheets");
    if (!f || !a || a->kind != ARRAY || n <= 0 || n > MAX_SHEETS ||
        count(get(layout, "master")) > MAX_SHEET_ITEMS)
        return false;
    for (int i = 0; i < n; i++)
        if (!at(a, order ? order[i] : i))
            return false;
    Pdf *d = calloc(1, sizeof *d);
    if (d)
        d->style = style;
    if (!d)
        return false;
    HRESULT init = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    d->file = f;
    d->font = 3 + n;
    d->info = d->font + 4;
    fputs("%PDF-1.4\n%\xe2\xe3\xcf\xd3\n", f);
    bool ok = SUCCEEDED(CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                                         &IID_IWICImagingFactory, (void **)&d->factory)) &&
              object(d, 1);
    if (ok) {
        fputs("<< /Type /Catalog /Pages 2 0 R >>\nendobj\n", f);
        ok = object(d, 2);
        fprintf(f, "<< /Type /Pages /Count %d /Kids [", n);
        for (int i = 0; i < n; i++)
            fprintf(f, "%d 0 R ", i + 3);
        fputs("] >>\nendobj\n", f);
        d->n = d->info;
    }
    for (int i = 0; ok && i < n; i++)
        ok = record_page(d, layout, at(a, order ? order[i] : i), i);
    if (ok)
        ok = finish_pdf(d, layout);
    if (d->factory)
        IWICImagingFactory_Release(d->factory);
    if (SUCCEEDED(init))
        CoUninitialize();
    free(d);
    return ok;
}
