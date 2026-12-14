#include "exchange.h"
#include <ctype.h>
#include <objbase.h>
#include <fcntl.h>
#include <io.h>

/* Keep the entity section on disk until the layer table and extents are known.
   Closing the handle removes the spool, including on a failed export. */
FILE *scratch_stream(void) {
    GUID key;
    wchar_t temp[MAX_PATH], guid[48], path[MAX_PATH];
    DWORD n = GetTempPathW(COUNT(temp), temp);
    if (!n || n >= COUNT(temp) || FAILED(CoCreateGuid(&key)) || !StringFromGUID2(&key, guid, COUNT(guid)) ||
        swprintf(path, COUNT(path), L"%lsOpenArchitect-%ls.tmp", temp, guid) < 0)
        return NULL;
    HANDLE h = CreateFileW(path, GENERIC_WRITE | GENERIC_READ, 0, NULL, CREATE_NEW,
                           FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE, NULL);
    if (h == INVALID_HANDLE_VALUE)
        return NULL;
    int fd = _open_osfhandle((intptr_t)h, _O_RDWR | _O_BINARY | _O_NOINHERIT);
    if (fd < 0) {
        CloseHandle(h);
        return NULL;
    }
    FILE *f = _fdopen(fd, "w+b");
    if (!f)
        _close(fd);
    return f;
}
enum { MAX_OUTPUT_LAYERS = 8192, FIRST_LAYER = 0x100, FIRST_HANDLE = 0x10000, MAX_ENTITIES = 2000000 };
static const int64_t max_bytes = 512LL * 1024 * 1024;
typedef struct {
    char name[256];
    int counts[256], aci;
} OutLayer;
struct DxfWriter {
    FILE *file;
    const DxfUnit *unit;
    Bounds box;
    double zmin, zmax, zoom, scale;
    Json *options;
    int n, allocated, count, layer;
    int *hash;
    OutLayer *layers;
    char prefix[512], name[256];
    bool rgb, fills, patterns, centerlines, failed;
};
static uint32_t to_rgb(COLORREF c) {
    return ((uint32_t)GetRValue(c) << 16) | ((uint32_t)GetGValue(c) << 8) | GetBValue(c);
}
static COLORREF from_rgb(uint32_t c) {
    return RGB(c >> 16, c >> 8, c);
}
static void ascii_layer(char out[256], const char *name) {
    wchar_t wide0[1536];
    wide(wide0, COUNT(wide0), name);
    int p = 0;
    bool space = false;
    for (int i = 0; wide0[i] && p < 250; i++) {
        wchar_t c = wide0[i];
        if (c <= 32) {
            space = p > 0;
            continue;
        }
        if (space && p < 249)
            out[p++] = ' ';
        space = false;
        if (c >= 127) {
            bool pair = c >= 0xd800 && c <= 0xdbff;
            if (p + (pair ? 14 : 7) > 250)
                break;
            p += snprintf(out + p, (size_t)256 - p, "\\U+%04X", (unsigned)c);
            if (pair && wide0[i + 1] >= 0xdc00 && wide0[i + 1] <= 0xdfff)
                p += snprintf(out + p, (size_t)256 - p, "\\U+%04X", (unsigned)wide0[++i]);
        } else
            out[p++] = strchr("<>/\\\":;?*|=,\x60", c) ? '_' : (char)c;
    }
    if (!p)
        out[p++] = '0';
    out[p] = 0;
}
static int output_layer(DxfWriter *w) {
    if (w->layer >= 0)
        return w->layer;
    unsigned key = 2166136261U;
    for (const char *p = w->name; *p; p++)
        key = (key ^ (unsigned)toupper((unsigned char)*p)) * 16777619u;
    key %= 2 * MAX_OUTPUT_LAYERS;
    while (w->hash[key]) {
        int i = w->hash[key] - 1;
        if (!_stricmp(w->layers[i].name, w->name))
            return w->layer = i;
        key = (key + 1) % (2 * MAX_OUTPUT_LAYERS);
    }
    if (w->n >= MAX_OUTPUT_LAYERS) {
        w->failed = true;
        return 0;
    }
    if (w->n == w->allocated) {
        w->allocated = w->allocated ? 2 * w->allocated : 16;
        w->layers = resize(w->layers, (size_t)w->allocated * sizeof *w->layers);
    }
    OutLayer *layer = w->layers + w->n;
    *layer = (OutLayer){.aci = 7};
    strcpy(layer->name, w->name);
    w->hash[key] = w->n + 1;
    return w->layer = w->n++;
}
void dxf_layer(DxfWriter *w, const char *name, bool source) {
    if (!w || w->failed)
        return;
    if (!name || !*name)
        name = "0";
    if (!source && !w->centerlines) {
        if (!strncmp(name, "cad:", 4))
            name += 4;
        else {
            Json *l = find_id(get(app.lib.data, "layers"), name);
            if (!l)
                l = find_id(get(plan(), "userLayers"), !strncmp(name, "user:", 5) ? name + 5 : name);
            if (*text(l, "name"))
                name = text(l, "name");
        }
    }
    char full[1440];
    format_utf8(full, sizeof full, "%s%.900s", w->prefix, name);
    ascii_layer(w->name, full);
    w->layer = -1;
}
DxfWriter *dxf_begin(Json *options) {
    FILE *file = scratch_stream();
    if (!file)
        return NULL;
    DxfWriter *w = calloc(1, sizeof *w);
    if (!w) {
        fclose(file);
        return NULL;
    }
    w->hash = calloc(2 * MAX_OUTPUT_LAYERS, sizeof *w->hash);
    if (!w->hash) {
        fclose(file);
        free(w);
        return NULL;
    }
    w->file = file;
    w->unit = dxf_unit(text(options, "units"));
    w->scale = 1 / w->unit->scale;
    w->zoom = clamp(number(options, "zoom", 2), .01, 256);
    w->options = options;
    w->rgb = !option(options, "aci", true);
    w->fills = option(options, "fills", true);
    w->patterns = option(options, "patterns", true);
    w->centerlines = flag(options, "centerlines");
    dxf_layer(w, "0", true);
    output_layer(w);
    return w;
}
bool dxf_ready(const DxfWriter *w) {
    return w && !w->failed;
}
bool dxf_centerlines(const DxfWriter *w) {
    return w && w->centerlines;
}
static int weight_code(double px) {
    static const int values[] = {0,  5,  9,  13, 15, 18,  20,  25,  30,  35,  40,  50,
                                 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211};
    int best = 0;
    for (int i = 1; i < COUNT(values); i++)
        if (fabs(px * 25 - values[i]) < fabs(px * 25 - best))
            best = values[i];
    return best;
}
static bool begin(DxfWriter *w, const char *type, uint32_t color0, double width, int dash, bool fill) {
    if (!dxf_ready(w))
        return false;
    if (w->count >= MAX_ENTITIES || ((w->count & 127) == 0 && _ftelli64(w->file) > max_bytes)) {
        w->failed = true;
        return false;
    }
    int i = output_layer(w);
    if (w->failed)
        return false;
    OutLayer *layer = w->layers + i;
    int aci = cad_nearest(color0, fill);
    layer->counts[aci]++;
    if (layer->counts[aci] > layer->counts[layer->aci])
        layer->aci = aci;
    FILE *f = w->file;
    /* AutoCAD resolves layer references without regard to case. Keep one
       table record but preserve the source spelling on each entity. */
    fprintf(f, "0\n%s\n5\n%X\n330\n20\n100\nAcDbEntity\n8\n%s\n62\n%d\n", type, FIRST_HANDLE + w->count++,
            w->name, aci);
    if (w->rgb && aci != 7)
        fprintf(f, "420\n%u\n", color0 & 0xffffff);
    if (width >= 0)
        fprintf(f, "370\n%d\n", weight_code(width));
    if (dash >= 1 && dash <= 4) {
        static const char *const styles[] = {"", "DASHED", "DOT", "CENTER", "HIDDEN"};
        fprintf(f, "6\n%s\n", styles[dash]);
    }
    if (ferror(f))
        w->failed = true;
    return !w->failed;
}
static void track(DxfWriter *w, V p) {
    if (!isfinite(p.x + p.y) || fabs(p.x) > 1e12 || fabs(p.y) > 1e12)
        w->failed = true;
    else
        include(&w->box, p);
}
static V dxf_xy(DxfWriter *w, V p) {
    return v(w->scale * p.x, -w->scale * p.y);
}
static void write_xy(DxfWriter *w, int index, V p, bool z) {
    if (w->failed)
        return;
    p = dxf_xy(w, p);
    track(w, p);
    fprintf(w->file, "%d\n%.13g\n%d\n%.13g\n", 10 + index, p.x, 20 + index, p.y);
    if (z)
        fprintf(w->file, "%d\n0\n", 30 + index);
}
static double degrees_of(double rad) {
    double a = fmod(rad * 180 / PI, 360);
    return a < 0 ? a + 360 : a;
}
static void hatch(DxfWriter *w, const V *q, int n, COLORREF ink, double angle, double spacing, bool crossed,
                  bool circle) {
    bool patterned = spacing > 0;
    if (n < 2 || (patterned ? !w->patterns : !w->fills) || !begin(w, "HATCH", to_rgb(ink), -1, 0, !patterned))
        return;
    FILE *f = w->file;
    fprintf(f,
            "100\nAcDbHatch\n10\n0\n20\n0\n30\n0\n210\n0\n220\n0\n230\n1\n2\n%s\n70\n%d\n71\n0\n"
            "91\n1\n92\n3\n72\n%d\n73\n1\n93\n%d\n",
            patterned ? "_USER" : "SOLID", !patterned, circle, n);
    V sum = {0};
    for (int i = 0; i < n; i++) {
        write_xy(w, 0, q[i], false);
        if (circle)
            fputs("42\n1\n", f);
        sum = add(sum, q[i]);
    }
    fprintf(f, "97\n0\n75\n1\n76\n%d\n", !patterned);
    if (patterned) {
        spacing *= w->scale;
        fprintf(f, "52\n%.12g\n41\n%.12g\n77\n%d\n78\n%d\n", degrees_of(-angle), spacing, crossed, 1 + crossed);
        for (int i = 0; i <= crossed; i++) {
            double a = -angle + i * PI / 2;
            fprintf(f, "53\n%.12g\n43\n0\n44\n0\n45\n%.12g\n46\n%.12g\n79\n0\n", degrees_of(a),
                    -sin(a) * spacing, cos(a) * spacing);
        }
    }
    fputs("98\n1\n", f);
    write_xy(w, 0, mul(sum, 1. / n), false);
}
void dxf_pattern(DxfWriter *w, const V *p, int n, COLORREF ink, double angle, double spacing, bool crossed) {
    if (spacing > 0 && n >= 3)
        hatch(w, p, n, ink, angle, spacing, crossed, false);
}
void dxf_path(DxfWriter *w, const V *p, int n, bool closed, COLORREF stroke, COLORREF fill, double width,
              int dash) {
    if (!dxf_ready(w) || n < 2)
        return;
    if (closed && n >= 3 && fill != CLR_INVALID)
        hatch(w, p, n, fill, 0, 0, false, false);
    if (stroke == CLR_INVALID && fill == CLR_INVALID)
        return;
    bool line = n == 2 && !closed, outline = stroke == CLR_INVALID;
    uint32_t color0 = to_rgb(outline ? fill : stroke);
    if (!begin(w, line ? "LINE" : "LWPOLYLINE", color0, outline ? .5 : width, dash, outline))
        return;
    if (line) {
        fputs("100\nAcDbLine\n", w->file);
        write_xy(w, 0, p[0], true);
        write_xy(w, 1, p[1], true);
    } else {
        fprintf(w->file, "100\nAcDbPolyline\n90\n%d\n70\n%d\n43\n0\n", n, closed);
        for (int i = 0; i < n; i++)
            write_xy(w, 0, p[i], false);
    }
}

void dxf_circle(DxfWriter *w, V c, double radius, double angle, double sweep, COLORREF ink, COLORREF fill,
                double width, int dash) {
    if (!isfinite(radius + angle + sweep) || radius <= 0 || !dxf_ready(w))
        return;
    bool full = fabs(sweep) >= 2 * PI - 1e-6;
    if (full && fill != CLR_INVALID) {
        V q[] = {sub(c, v(radius, 0)), add(c, v(radius, 0))};
        hatch(w, q, 2, fill, 0, 0, false, true);
    }
    bool outline = ink == CLR_INVALID;
    if ((outline && fill == CLR_INVALID) || !begin(w, full ? "CIRCLE" : "ARC", to_rgb(outline ? fill : ink),
                                                   outline ? .5 : width, outline ? 0 : dash, outline))
        return;
    fputs("100\nAcDbCircle\n", w->file);
    write_xy(w, 0, c, true);
    fprintf(w->file, "40\n%.13g\n", radius * w->scale);
    double start = sweep > 0 ? -angle - sweep : -angle;
    if (!full)
        fprintf(w->file, "100\nAcDbArc\n50\n%.13g\n51\n%.13g\n", degrees_of(start),
                degrees_of(start + fabs(sweep)));
    DxfItem item = {.kind = full ? IMPORT_CIRCLE : IMPORT_ARC,
                    .anchor = dxf_xy(w, c),
                    .radius = radius * w->scale,
                    .angle = start,
                    .sweep = fabs(sweep)};
    dxf_bounds(&w->box, &item);
}
static void spot(DxfWriter *w, V pos, COLORREF ink) {
    if (begin(w, "POINT", to_rgb(ink), -1, 0, false)) {
        fputs("100\nAcDbPoint\n", w->file);
        write_xy(w, 0, pos, true);
    }
}
static int stroke_code(const char *style) {
    if (!style)
        return 0;
    return SAME(style, "dashed")                         ? 1
           : SAME(style, "dot") || SAME(style, "dotted") ? 2
           : SAME(style, "center")                       ? 3
           : SAME(style, "hidden")                       ? 4
                                                         : 0;
}
bool dxf_shape(DxfWriter *w, Json *o) {
    Json *pts = get(o, "pts");
    if (!count(pts) || flag(o, "oval"))
        return false;
    V c = xy(at(pts, 0));
    COLORREF ink = from_rgb(color(text(o, "color"), 0x2b2a26));
    COLORREF fill = *text(o, "fill") ? from_rgb(color(text(o, "fill"), 0xffffff)) : CLR_INVALID;
    int dash = stroke_code(text(o, "dash"));
    double weight = number(o, "weight", 1);
    if (is(o, "kind", "point"))
        spot(w, c, ink);
    else if (is(o, "kind", "circle"))
        dxf_circle(w, c, num(o, "r"), 0, 2 * PI, ink, fill, weight, dash);
    else if (is(o, "kind", "arc") && count(pts) == 3) {
        V center;
        double sweep;
        if (!arc_geometry(c, xy(at(pts, 1)), xy(at(pts, 2)), &center, &sweep))
            return false;
        dxf_circle(w, center, dist(c, center), atan2(c.y - center.y, c.x - center.x), sweep, ink, fill, weight,
                   dash);
    } else if (is(o, "kind", "ellipse")) {
        double rx = num(o, "rx"), ry = num(o, "ry"), angle = num(o, "rot");
        if (rx <= 0 || ry <= 0)
            return true;
        V major = rotate(v(fmax(rx, ry), 0), angle + (ry > rx ? PI / 2 : 0));
        if (fill != CLR_INVALID && w->fills) {
            CadPath path = cad_path(o, 128);
            hatch(w, path.p, path.n, fill, 0, 0, false, false);
            free(path.p);
        }
        if (!begin(w, "ELLIPSE", to_rgb(ink), weight, dash, false))
            return true;
        fputs("100\nAcDbEllipse\n", w->file);
        write_xy(w, 0, c, true);
        V axis = dxf_xy(w, major), a = rotate(v(rx, 0), angle), b = rotate(v(0, ry), angle);
        V span = v(hypot(a.x, b.x), hypot(a.y, b.y));
        track(w, dxf_xy(w, sub(c, span)));
        track(w, dxf_xy(w, add(c, span)));
        fprintf(w->file, "11\n%.13g\n21\n%.13g\n31\n0\n40\n%.13g\n41\n0\n42\n6.283185307179586\n", axis.x,
                axis.y, fmin(rx, ry) / fmax(rx, ry));
    } else
        return false;
    return true;
}
/* DXF versions before 2007 use Unicode escapes. Encode each UTF-16 word so
   characters outside the basic plane survive the return trip as well. */
static char *escaped_label(const char *s, bool *multi) {
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, -1, NULL, 0);
    if (n <= 1 || n > 262144)
        return NULL;
    wchar_t *wide0 = resize(NULL, (size_t)n * sizeof *wide0);
    wide(wide0, n, s);
    *multi = wcspbrk(wide0, L"\r\n") != NULL;
    size_t length0 = 0;
    for (int i = 0; i < n - 1; i++)
        length0 += wide0[i] >= 127 || wide0[i] == '%' ? 7 : 1;
    if (length0 > 249)
        *multi = true;
    char *out = resize(NULL, (size_t)n * 7 + 1), *p = out;
    for (int i = 0; i < n - 1; i++) {
        wchar_t c = wide0[i];
        if (c == '\n' || c == '\r') {
            if (c == '\r' && wide0[i + 1] == '\n')
                i++;
            *p++ = '\\';
            *p++ = 'P';
        } else if (c >= 127 || c == '%' || (c == '\\' && wide0[i + 1] == 'U'))
            p += snprintf(p, 8, "\\U+%04X", (unsigned)c);
        else if (c >= 32 || c == '\t') {
            if (*multi && (c == '\\' || c == '{' || c == '}'))
                *p++ = '\\';
            *p++ = c == '\t' ? ' ' : (char)c;
        }
    }
    *p = 0;
    free(wide0);
    return out;
}
void dxf_caption(DxfWriter *w, V p, const char *s, double size, double angle, COLORREF ink, UINT align,
                 int baseline) {
    if (!dxf_ready(w) || !s || !s[strspn(s, " \t\r\n")] || size <= 0)
        return;
    bool multi = false;
    char *encoded = escaped_label(s, &multi);
    if (!encoded) {
        w->failed = true;
        return;
    }
    if (!begin(w, multi ? "MTEXT" : "TEXT", to_rgb(ink), -1, 0, false)) {
        free(encoded);
        return;
    }
    FILE *f = w->file;
    int col = align == TA_CENTER ? 1 : align == TA_RIGHT ? 2 : 0;
    fprintf(f, "100\n%s\n", multi ? "AcDbMText" : "AcDbText");
    write_xy(w, 0, p, true);
    fprintf(f, "40\n%.13g\n", size * w->scale);
    if (multi) {
        int row = baseline == 2 ? 0 : baseline == 1 ? 1 : 2;
        fprintf(f, "41\n0\n71\n%d\n72\n1\n", 1 + row * 3 + col);
        const char *t = encoded;
        size_t left = strlen(t);
        while (left > 250) {
            size_t chunk = 250;
            /* Keep Unicode escapes together across continuation records. */
            for (size_t j = 244; j < 250; j++)
                if (t[j] == '\\' && t[j + 1] == 'U' && t[j + 2] == '+') {
                    chunk = j;
                    break;
                }
            fprintf(f, "3\n%.*s\n", (int)chunk, t);
            left -= chunk;
            t += chunk;
        }
        fprintf(f, "1\n%s\n7\nStandard\n11\n%.13g\n21\n%.13g\n31\n0\n", t, cos(angle), -sin(angle));
    } else {
        fprintf(f, "1\n%s\n50\n%.13g\n7\nStandard\n72\n%d\n", encoded, degrees_of(-angle), col);
        write_xy(w, 1, p, true);
        fprintf(f, "100\nAcDbText\n73\n%d\n", baseline + 1);
    }
    free(encoded);
}
bool dxf_primitive(DxfWriter *w, const ImportElement *e) {
    dxf_layer(w, e->layer, true);
    int dash = stroke_code(e->dash);
    double width = e->weight < 0 ? .75 : e->weight / 25;
    COLORREF ink = from_rgb(flag(e->owner, "mono") ? cad_paper_color(e->color, e->fill, true) : e->color);
    COLORREF stroke = e->fill ? CLR_INVALID : ink, fill = e->fill ? ink : CLR_INVALID;
    if (e->kind == IMPORT_PATH) {
        if (e->hatch)
            dxf_pattern(w, e->points, e->n, ink, e->angle, e->spacing, false);
        else
            dxf_path(w, e->points, e->n, e->closed || e->fill, stroke, fill, width, e->fill ? 0 : dash);
    } else if (e->kind == IMPORT_CIRCLE || e->kind == IMPORT_ARC) {
        dxf_circle(w, e->anchor, e->radius, e->angle, e->kind == IMPORT_CIRCLE ? 2 * PI : e->sweep, stroke,
                   fill, width, dash);
    } else if (e->kind == IMPORT_POINT)
        spot(w, e->anchor, ink);
    else if (e->kind == IMPORT_LABEL) {
        UINT align = is(e->source, "ha", "c") ? TA_CENTER : is(e->source, "ha", "r") ? TA_RIGHT : TA_LEFT;
        int base = is(e->source, "va", "t") ? 2 : is(e->source, "va", "m") ? 1 : 0;
        dxf_caption(w, e->anchor, text(e->source, "s"), e->height, e->angle, ink, align, base);
    }
    return dxf_ready(w);
}
/* Input axes are the native 3D scene's X, height, plan Y, in inches. */
bool dxf_face(DxfWriter *w, const V3 q[3], uint32_t color0) {
    if (!begin(w, "3DFACE", color0, -1, 0, true))
        return false;
    fputs("100\nAcDbFace\n", w->file);
    for (int i = 0; i < 4; i++) {
        V3 p = q[i == 3 ? 2 : i];
        V pos = dxf_xy(w, v(p.x, p.z));
        double z = p.y * w->scale;
        if (!isfinite(z))
            return false;
        track(w, pos);
        w->zmin = fmin(w->zmin, z);
        w->zmax = fmax(w->zmax, z);
        fprintf(w->file, "%d\n%.13g\n%d\n%.13g\n%d\n%.13g\n", 10 + i, pos.x, 20 + i, pos.y, 30 + i, z);
    }
    return dxf_ready(w);
}

/* Stable handles below 0x100 for built-in records, then layers. Geometry
   starts at 0x10000 so names and counts can be discovered while streaming. */
static void table(FILE *f, const char *name, int handle, int n) {
    fprintf(f, "0\nTABLE\n2\n%s\n5\n%X\n330\n0\n100\nAcDbSymbolTable\n70\n%d\n", name, handle, n);
}
static void record(FILE *f, const char *type, int h, int owner0, const char *subtype) {
    fprintf(f, "0\n%s\n5\n%X\n330\n%X\n100\nAcDbSymbolTableRecord\n100\nAcDb%sTableRecord\n", type, h, owner0,
            subtype);
}
static void line_type(FILE *f, int h, const char *name, int n, const double *pattern, double scale) {
    record(f, "LTYPE", h, 3, "Linetype");
    double total = 0;
    for (int i = 0; i < n; i++)
        total += fabs(pattern[i]);
    fprintf(f, "2\n%s\n70\n0\n3\n%s\n72\n65\n73\n%d\n40\n%.10g\n", name, name, n, total * scale);
    for (int i = 0; i < n; i++)
        fprintf(f, "49\n%.10g\n74\n0\n", pattern[i] * scale);
}
static void end_dxf_table(FILE *f) {
    fputs("0\nENDTAB\n", f);
}
static void space_block(FILE *f, const char *name, bool paper) {
    int h = 0x22 + paper * 2, owner0 = 0x20 + paper;
    const char *flag0 = paper ? "67\n1\n" : "";
    fprintf(f,
            "0\nBLOCK\n5\n%X\n330\n%X\n100\nAcDbEntity\n%s8\n0\n100\nAcDbBlockBegin\n"
            "2\n%s\n70\n0\n10\n0\n20\n0\n30\n0\n3\n%s\n1\n\n"
            "0\nENDBLK\n5\n%X\n330\n%X\n100\nAcDbEntity\n%s8\n0\n100\nAcDbBlockEnd\n",
            h, owner0, flag0, name, name, h + 1, owner0, flag0);
}
static void write_header(DxfWriter *w, FILE *f) {
    V lo = w->box.lo, hi = w->box.hi;
    const char *version = w->rgb || is(w->options, "version", "AC1018") ? "AC1018" : "AC1015";
    bool metric = w->unit->code >= 4 && w->unit->code <= 6;
    fprintf(f,
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n%s\n9\n$DWGCODEPAGE\n3\nANSI_1252\n"
            "9\n$INSBASE\n10\n0\n20\n0\n30\n0\n"
            "9\n$EXTMIN\n10\n%.13g\n20\n%.13g\n30\n%.13g\n9\n$EXTMAX\n10\n%.13g\n20\n%.13g\n30\n%.13g\n"
            "9\n$LIMMIN\n10\n%.13g\n20\n%.13g\n9\n$LIMMAX\n10\n%.13g\n20\n%.13g\n"
            "9\n$LTSCALE\n40\n1\n9\n$TEXTSTYLE\n7\nStandard\n9\n$CLAYER\n8\n0\n"
            "9\n$LUNITS\n70\n%d\n9\n$INSUNITS\n70\n%d\n9\n$MEASUREMENT\n70\n%d\n9\n$HANDSEED\n5\n%X\n"
            "0\nENDSEC\n0\nSECTION\n2\nCLASSES\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n",
            version, lo.x, lo.y, w->zmin, hi.x, hi.y, w->zmax, lo.x, lo.y, hi.x, hi.y, metric ? 2 : 4,
            w->unit->code, metric, FIRST_HANDLE + w->count);
    table(f, "VPORT", 1, 1);
    record(f, "VPORT", 2, 1, "Viewport");
    fprintf(f,
            "2\n*Active\n70\n0\n10\n0\n20\n0\n11\n1\n21\n1\n12\n%.13g\n22\n%.13g\n"
            "13\n0\n23\n0\n14\n1\n24\n1\n15\n1\n25\n1\n16\n0\n26\n0\n36\n1\n17\n0\n27\n0\n37\n0\n"
            "40\n%.13g\n41\n1.6\n42\n50\n43\n0\n44\n0\n50\n0\n51\n0\n71\n0\n72\n100\n73\n1\n"
            "74\n3\n75\n0\n76\n0\n77\n0\n78\n0\n",
            (lo.x + hi.x) * .5, (lo.y + hi.y) * .5, 1.1 * fmax(1, fmax(hi.y - lo.y, (hi.x - lo.x) / 1.6)));
    end_dxf_table(f);
    table(f, "LTYPE", 3, 7);
    const double dashed[] = {12, -6}, hidden[] = {6, -3}, dot0[] = {0, -4}, center[] = {16, -4, 3, -4};
    double scale = 2 * w->scale / w->zoom;
    line_type(f, 4, "ByBlock", 0, NULL, scale);
    line_type(f, 5, "ByLayer", 0, NULL, scale);
    line_type(f, 6, "Continuous", 0, NULL, scale);
    line_type(f, 7, "DASHED", 2, dashed, scale);
    line_type(f, 8, "HIDDEN", 2, hidden, scale);
    line_type(f, 9, "DOT", 2, dot0, scale);
    line_type(f, 10, "CENTER", 4, center, scale);
    end_dxf_table(f);
    table(f, "LAYER", 11, w->n);
    for (int i = 0; i < w->n; i++) {
        OutLayer *l = w->layers + i;
        record(f, "LAYER", FIRST_LAYER + i, 11, "Layer");
        fprintf(f, "2\n%s\n70\n0\n62\n%d\n6\nContinuous\n370\n-3\n", l->name, l->aci);
    }
    end_dxf_table(f);
    table(f, "STYLE", 12, 1);
    record(f, "STYLE", 13, 12, "TextStyle");
    fputs("2\nStandard\n70\n0\n40\n0\n41\n1\n50\n0\n71\n0\n42\n2.5\n3\narial.ttf\n4\n\n", f);
    end_dxf_table(f);
    table(f, "VIEW", 14, 0);
    end_dxf_table(f);
    table(f, "UCS", 15, 0);
    end_dxf_table(f);
    table(f, "APPID", 16, 1);
    record(f, "APPID", 17, 16, "RegApp");
    fputs("2\nACAD\n70\n0\n", f);
    end_dxf_table(f);
    table(f, "DIMSTYLE", 18, 1);
    fputs("100\nAcDbDimStyleTable\n71\n1\n340\n13\n0\nDIMSTYLE\n105\n13\n330\n12\n"
          "100\nAcDbSymbolTableRecord\n100\nAcDbDimStyleTableRecord\n2\nStandard\n70\n0\n",
          f);
    end_dxf_table(f);
    table(f, "BLOCK_RECORD", 0x1f, 2);
    record(f, "BLOCK_RECORD", 0x20, 0x1f, "Block");
    fputs("2\n*Model_Space\n", f);
    record(f, "BLOCK_RECORD", 0x21, 0x1f, "Block");
    fputs("2\n*Paper_Space\n", f);
    end_dxf_table(f);
    fputs("0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n", f);
    space_block(f, "*Model_Space", false);
    space_block(f, "*Paper_Space", true);
    fputs("0\nENDSEC\n0\nSECTION\n2\nENTITIES\n", f);
}
bool dxf_finish(DxfWriter *w, FILE *out) {
    if (!w)
        return false;
    bool ok = out && !w->failed && w->count && !ferror(w->file) && _ftelli64(w->file) <= max_bytes &&
              !_fseeki64(w->file, 0, SEEK_SET);
    if (ok) {
        write_header(w, out);
        char data[32768];
        size_t n;
        while ((n = fread(data, 1, sizeof data, w->file)) > 0)
            if (fwrite(data, 1, n, out) != n) {
                ok = false;
                break;
            }
        fputs("0\nENDSEC\n0\nSECTION\n2\nOBJECTS\n0\nDICTIONARY\n5\n26\n330\n0\n"
              "100\nAcDbDictionary\n281\n1\n3\nACAD_GROUP\n350\n27\n"
              "0\nDICTIONARY\n5\n27\n330\n26\n100\nAcDbDictionary\n281\n1\n0\nENDSEC\n0\nEOF\n",
              out);
        ok = ok && !ferror(out) && !ferror(w->file) && _ftelli64(out) <= max_bytes;
    }
    fclose(w->file);
    free(w->hash);
    free(w->layers);
    free(w);
    return ok;
}
bool dxf_write(FILE *out, Json *options) {
    DxfWriter *w = dxf_begin(options);
    if (!w)
        return false;
    bool all = flag(options, "all");
    Json *levels = get(plan(), "levels");
    EACH (levels, i) {
        if (!all && i != app.level)
            continue;
        if (all) {
            if (w->centerlines)
                snprintf(w->prefix, sizeof w->prefix, "Floor_%d_", i + 1);
            else
                format_utf8(w->prefix, sizeof w->prefix, "%.480s - ", text(at(levels, i), "name"));
        }
        dxf_layer(w, "0", true);
        if (!dxf_floor_plan(w, i, options)) {
            w->failed = true;
            break;
        }
    }
    return dxf_finish(w, out);
}
bool save_dxf(const wchar_t *path, Json *options) {
    FileOutput out;
    FILE *stream = begin_output(&out, path);
    return stream && end_output(&out, dxf_write(stream, options));
}

/* These choices are session preferences. Layer IDs always come from the
   current document and the floor command supplies the starting scope. */
typedef struct {
    char unit[8], scale[8], version[10], dwg_version[12];
    bool fills, patterns, aci;
} DrawingChoice;
static DrawingChoice drawing_choice = {"", "48", "AC1015", "ACAD2018", true, true, true};

typedef struct {
    Json *options;
    char indexed_version[10];
    bool indexed;
} ExportFields;
static void drawing_fields(HWND h, Json *changes, void *context) {
    ExportFields *fields = context;
    Json *draft = inspector_draft(fields->options, changes);
    bool aci = flag(draft, "aci"), dwg = is(draft, "format", "dwg");
    if (aci) {
        if (fields->indexed && get(changes, "version"))
            snprintf(fields->indexed_version, sizeof fields->indexed_version, "%s", text(changes, "version"));
        setstr(draft, "version", fields->indexed_version);
    } else
        setstr(draft, "version", "AC1018");
    fields->indexed = aci;
    sync_inspector_field(h, fields->options, changes, draft, "version");
    enable_inspector_field(h, "version", aci && !dwg);
    enable_inspector_field(h, "dwgVersion", dwg);
    drop(draft);
}
bool export_drawing(int command) {
    bool dwg = command == DWG_FILE || command == DWG_ALL_FILE;
    bool all = command == DXF_ALL_FILE || command == DWG_ALL_FILE;
    wchar_t converter[MAX_PATH] = {0};
    bool available = find_converter(converter);
    Json *options = node(OBJECT);
    DrawingChoice *s = &drawing_choice;
    setstr(options, "format", dwg ? "dwg" : "dxf");
    setstr(options, "scope", all ? "all" : "current");
    setstr(options, "layerSetId", text(plan(), "activeLayerSet"));
    setstr(options, "units", s->unit[0] ? s->unit : units(plan()) >= MM ? "mm" : "in");
    setstr(options, "scale", s->scale);
    setstr(options, "version", s->version);
    setstr(options, "dwgVersion", s->dwg_version);
    setbool(options, "fills", s->fills);
    setbool(options, "patterns", s->patterns);
    setbool(options, "aci", s->aci);
    const Setting fields[] = {
        {L"Drawing", "scope", L"Floors", CHOICE, 0, 0, 0,
         "current=Current floor|all=All floors (prefix layers with floor name)"},
        {L"Drawing", "layerSetId", L"Layer set", CHOICE, 0, 0, 0, NULL, get(plan(), "layerSets")},
        {L"Drawing", "units", L"Drawing units", CHOICE, 0, 0, 0,
         "in=Inches|ft=Feet|mm=Millimeters|cm=Centimeters|m=Meters"},
        {L"Drawing", "scale", L"Text and symbol scale", CHOICE, 0, 0, 0,
         "96=1/8\" to 1 foot (1:96)|64=3/16\" to 1 foot (1:64)|48=1/4\" to 1 foot (1:48)|24=1/2\" to 1 foot "
         "(1:24)|50=1:50|100=1:100|200=1:200"},
        {L"Drawing", "fills", L"Export filled areas", CHECK_BOX, 1},
        {L"Drawing", "patterns", L"Export pattern lines", CHECK_BOX, 1},
        {L"Drawing", "aci", L"Use AutoCAD index colors", CHECK_BOX, 1},
        {L"Drawing", "_size", L"Dimensions", READ_FIELD, 0, 0, 0, "All objects are exported at full size."},
        {L"File", "format", L"File format", CHOICE, 0, 0, 0,
         available ? "dxf=DXF (ASCII)|dwg=DWG (ODA File Converter)"
                   : "dxf=DXF (ASCII)|dwg=DWG (requires ODA File Converter)"},
        {L"File", "version", L"DXF version", CHOICE, 0, 0, 0, "AC1015=AutoCAD 2000|AC1018=AutoCAD 2004"},
        {L"File", "dwgVersion", L"DWG version", CHOICE, 0, 0, 0,
         "ACAD2018=AutoCAD 2018|ACAD2013=AutoCAD 2013|ACAD2010=AutoCAD 2010|ACAD2007=AutoCAD "
         "2007|ACAD2004=AutoCAD 2004|ACAD2000=AutoCAD 2000"},
        {L"File", "_rgb", L"RGB colors", READ_FIELD, 0, 0, 0, "True color uses DXF 2004."}};
    Inspector ui = {L"Export Drawing", options, fields, COUNT(fields), app.main};
    ExportFields context = {options};
    snprintf(context.indexed_version, sizeof context.indexed_version, "%s", s->version);
    ui.context = &context;
    ui.on_edit = drawing_fields;
    bool ok = true;
    if (inspect_settings(&ui)) {
        dwg = is(options, "format", "dwg");
        all = is(options, "scope", "all");
        s->aci = flag(options, "aci");
        s->fills = flag(options, "fills");
        s->patterns = flag(options, "patterns");
        snprintf(s->unit, sizeof s->unit, "%s", text(options, "units"));
        snprintf(s->scale, sizeof s->scale, "%s", text(options, "scale"));
        snprintf(s->version, sizeof s->version, "%s", context.indexed_version);
        snprintf(s->dwg_version, sizeof s->dwg_version, "%s", text(options, "dwgVersion"));
        setbool(options, "all", all);
        setnum(options, "zoom", 96. / fmax(1, atof(s->scale)));
        if (dwg || !s->aci)
            setstr(options, "version", "AC1018");
        if (dwg && !available)
            notice(L"DWG requires ODA File Converter. Install it in Program Files or export a DXF drawing.");
        else {
            wchar_t *path = file_buffer();
            export_filename(path, NULL, all ? NULL : text(floor_data(), "name"), dwg ? L".dwg" : L".dxf");
            if (select_file(path, true, dwg ? L"dwg" : L"dxf",
                            dwg ? L"AutoCAD drawing (*.dwg)\0*.dwg\0" : L"AutoCAD DXF (*.dxf)\0*.dxf\0")) {
                HCURSOR previous = SetCursor(LoadCursorW(NULL, IDC_WAIT));
                ok = dwg ? save_dwg(converter, path, options) : save_dxf(path, options);
                SetCursor(previous);
            }
            free(path);
        }
    }
    drop(options);
    return ok;
}
