#include "exchange.h"
#include <ctype.h>
#include <io.h>

/* The source buffer owns group values. Blocks refer to ranges of records,
   avoiding an independent tree per INSERT. Bound both input and expansion. */
enum {
    MAX_PAIRS = 2000000,
    MAX_RECORDS = 500000,
    MAX_ITEMS = 400000,
    MAX_VERTICES = 1000000,
    MAX_BLOCKS = 16384,
    MAX_VISITS = 3200000,
    MAX_NESTING = 16,
    MAX_LABEL = 1024 * 1024,
    MAX_LABEL_BYTES = 8 * 1024 * 1024
};
const DxfUnit dxf_units[6] = {{"in", 1, 1},        {"ft", 2, 12},       {"mm", 4, 1 / 25.4},
                              {"cm", 5, 1 / 2.54}, {"m", 6, 1 / .0254}, {"yd", 10, 36}};
const DxfUnit *dxf_unit(const char *name) {
    for (int i = 0; i < COUNT(dxf_units); i++)
        if (name && SAME(name, dxf_units[i].id))
            return dxf_units + i;
    return dxf_units;
}
const DxfUnit *dxf_guess(const DxfFile *d) {
    for (int i = 0; i < COUNT(dxf_units); i++)
        if (d->units == dxf_units[i].code)
            return dxf_units + i;
    V size = sub(d->extent.hi, d->extent.lo);
    double span0 = fmax(size.x, size.y);
    if (span0 <= 0)
        return dxf_units + (d->measurement == 1 ? 2 : 0);
    if (d->measurement == 1)
        return dxf_units + (span0 < 200 ? 4 : span0 < 5000 ? 3 : 2);
    return dxf_units + (span0 < 200 ? 1 : span0 < 5000 ? 0 : 2);
}
typedef struct {
    int code;
    char *value;
} Pair;
typedef struct {
    const char *name;
    Pair *p;
    int n;
} Rec;
typedef struct {
    const char *name;
    V base;
    int first, end;
} Block;
typedef struct {
    V u, v, origin;
} Map2;
static const Map2 identity = {{1, 0}, {0, 1}, {0, 0}};
typedef struct {
    Map2 map;
    int layer, weight, depth;
    uint32_t color;
    const char *dash;
} Instance;
typedef struct {
    DxfFile *file;
    Pair *pairs;
    int np;
    Rec *rec;
    int nr;
    Block *blocks;
    int nb, visits, budget;
    const Block *chain[MAX_NESTING];
    Json *linetypes;
    int layer_hash[IMPORT_LAYER_LIMIT * 2];
    bool failed;
} Decoder;

static void decode_codes(wchar_t *s, bool label);
static void decode_name(char *s) {
    if (!strstr(s, "\\U+"))
        return;
    int capacity = (int)strlen(s) + 1;
    if (capacity > 65536)
        return;
    wchar_t *w = resize(NULL, (size_t)capacity * sizeof *w);
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, -1, w, capacity)) {
        decode_codes(w, false);
        WideCharToMultiByte(CP_UTF8, 0, w, -1, s, capacity, NULL, NULL);
    }
    free(w);
}
static char *line_text(char **next, bool trim) {
    if (!**next)
        return NULL;
    char *s = *next, *end = s + strcspn(s, "\r\n");
    *next = end;
    if (*end) {
        char c = *end;
        *end = 0;
        (*next)++;
        if (c == '\r' && **next == '\n')
            (*next)++;
    }
    while (trim && end > s && isspace((unsigned char)end[-1]))
        *--end = 0;
    return s;
}
/* Older drawings may contain local text in both labels and layer names.
   Read only the ASCII header tags before converting the drawing as a unit. */
static UINT drawing_codepage(const char *s, size_t size) {
    size_t n = size < 65536 ? size : 65536;
    char *sample = resize(NULL, n + 1), *p = sample;
    memcpy(sample, s, n);
    sample[n] = 0;
    bool header = false;
    int pending = 0, version = 0;
    UINT page = 0;
    while (*p) {
        char *key = line_text(&p, true), *end;
        if (!key || !*key)
            continue;
        long code = strtol(key, &end, 10);
        char *value = line_text(&p, true);
        if (*end || !value)
            break;
        value += strspn(value, " \t");
        if (code == 999)
            continue;
        if (code == 0 && header)
            break;
        if (code == 2 && !_stricmp(value, "HEADER"))
            header = true;
        if (!header)
            continue;
        if (code == 9) {
            pending = !_stricmp(value, "$DWGCODEPAGE") ? 3 : !_stricmp(value, "$ACADVER") ? 1 : 0;
            continue;
        }
        if (code == 1 && pending == 1 && !_strnicmp(value, "AC", 2)) {
            long rev = strtol(value + 2, &end, 10);
            if (!*end && rev > 0 && rev <= 9999)
                version = (int)rev;
        }
        if (code == 3 && pending == 3) {
            const char *digits = !_strnicmp(value, "ANSI_", 5) ? value + 5
                                 : !_strnicmp(value, "DOS", 3) ? value + 3
                                                               : NULL;
            if (!_stricmp(value, "BIG5"))
                page = 950;
            else if (!_stricmp(value, "GB2312"))
                page = 936;
            else if (!_stricmp(value, "KSC5601"))
                page = 949;
            else if (!_stricmp(value, "JOHAB"))
                page = 1361;
            else if (!_stricmp(value, "MAC-ROMAN"))
                page = 10000;
            else if (digits) {
                unsigned long cp = strtoul(digits, &end, 10);
                if (!*end &&
                    ((cp >= 1250 && cp <= 1258) || cp == 874 || cp == 932 || cp == 936 || cp == 949 ||
                     cp == 950 || cp == 1361 || cp == 437 || (cp >= 850 && cp <= 869)) &&
                    IsValidCodePage((UINT)cp))
                    page = (UINT)cp;
            }
        }
        pending = 0;
        if (version && page)
            break;
    }
    free(sample);
    return version >= 1021 ? 0 : page;
}
static char *drawing_utf8(const char *s, size_t size) {
    if (!s || !size || size > LIMIT || memchr(s, 0, size))
        return NULL;
    bool marked = size >= 3 && !memcmp(s, "\xef\xbb\xbf", 3);
    if (marked) {
        s += 3;
        size -= 3;
    }
    if (!size || (size >= 18 && !memcmp(s, "AutoCAD Binary DXF", 18)))
        return NULL;
    int chars = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, (int)size, NULL, 0);
    // Pure ASCII includes the escaped Unicode written by the DXF exporter.
    UINT codepage = marked || (size_t)chars == size ? 0 : drawing_codepage(s, size);
    if (!codepage && chars) {
        char *copy0 = malloc(size + 1);
        if (copy0) {
            memcpy(copy0, s, size);
            copy0[size] = 0;
        }
        return copy0;
    }
    wchar_t *wide0 = malloc(size * sizeof *wide0);
    if (!wide0)
        return NULL;
    int n = MultiByteToWideChar(codepage ? codepage : 1252, 0, s, (int)size, wide0, (int)size);
    int length0 = n > 0 ? WideCharToMultiByte(CP_UTF8, 0, wide0, n, NULL, 0, NULL, NULL) : 0;
    char *out = length0 > 0 && length0 <= (int)LIMIT ? malloc((size_t)length0 + 1) : NULL;
    if (out) {
        WideCharToMultiByte(CP_UTF8, 0, wide0, n, out, length0, NULL, NULL);
        out[length0] = 0;
    }
    free(wide0);
    return out;
}
static double real_value(const char *value, double fallback) {
    if (!value)
        return fallback;
    char *end;
    double val = strtod(value, &end);
    return end != value && !*end && isfinite(val) && fabs(val) <= 1e12 ? val : fallback;
}
static bool read_records(Decoder *d, char *source) {
    char *next = source;
    int cap = 0, records = 0;
    while (*next) {
        char *code = line_text(&next, true), *end;
        if (!code || !*code)
            continue;
        long key = strtol(code, &end, 10);
        if (end == code || *end || key < 0 || key > 1071)
            return false;
        char *value = line_text(&next, key != 1 && key != 3);
        if (!value)
            return false;
        if (key != 1 && key != 3)
            value += strspn(value, " \t");
        if (key == 2 || key == 6 || key == 8)
            decode_name(value);
        if (key == 999)
            continue;
        if (d->np >= MAX_PAIRS)
            return false;
        if (d->np == cap) {
            cap = cap ? cap * 2 : 512;
            d->pairs = resize(d->pairs, (size_t)cap * sizeof *d->pairs);
        }
        d->pairs[d->np++] = (Pair){(int)key, value};
        if (!key) {
            if (++records > MAX_RECORDS)
                return false;
            if (!_stricmp(value, "EOF"))
                break;
        }
    }
    if (!records)
        return false;
    d->rec = calloc(records, sizeof *d->rec);
    if (!d->rec)
        return false;
    for (int i = 0; i < d->np; i++) {
        Pair *pair = d->pairs + i;
        if (pair->code == 0)
            d->rec[d->nr++] = (Rec){pair->value, pair + 1, 0};
        else if (d->nr)
            d->rec[d->nr - 1].n++;
    }
    return true;
}
static const char *field_value(Rec r, int key) {
    for (int i = 0; i < r.n; i++)
        if (r.p[i].code == key)
            return r.p[i].value;
    return NULL;
}
static const char *token(Rec r, int key) {
    const char *s = field_value(r, key);
    return s ? s : "";
}
static double value_or(Rec r, int key, double fallback) {
    return real_value(field_value(r, key), fallback);
}
static double value_at(Rec r, int key) {
    return value_or(r, key, 0);
}
static int integer(Rec r, int key, int fallback) {
    return (int)clamp(value_or(r, key, fallback), -1000000000, 1000000000);
}
static V position(Rec r, int key) {
    return v(value_at(r, key), value_at(r, key + 10));
}
static bool entity(Rec r, const char *name) {
    return !_stricmp(r.name, name);
}
static V map_dir(Map2 m, V p) {
    return add(mul(m.u, p.x), mul(m.v, p.y));
}
static V map_pos(Map2 m, V p) {
    return add(m.origin, map_dir(m, p));
}
static Map2 composition(Map2 outer, Map2 inner) {
    return (Map2){map_dir(outer, inner.u), map_dir(outer, inner.v), map_pos(outer, inner.origin)};
}
static double similarity(Map2 m) {
    double x = length(m.u), y = length(m.v);
    return x >= 1e-12 && y >= 1e-12 && fabs(x - y) <= 1e-6 * fmax(x, y) && fabs(dot(m.u, m.v)) <= 1e-6 * x * y
               ? x
               : 0;
}
static Map2 extrusion(Rec r) {
    double x = value_at(r, 210), y = value_at(r, 220), z = value_or(r, 230, 1);
    double len = sqrt(x * x + y * y + z * z);
    if (len < 1e-12 || (fabs(x) < 1e-12 && fabs(y) < 1e-12 && z > 0))
        return identity;
    x /= len;
    y /= len;
    z /= len;
    bool vertical = fabs(x) < 1. / 64 && fabs(y) < 1. / 64;
    double ax = vertical ? z : -y, ay = vertical ? 0 : x, az = vertical ? -x : 0;
    double size = sqrt(ax * ax + ay * ay + az * az);
    ax /= size;
    ay /= size;
    az /= size;
    return (Map2){v(ax, ay), v(y * az - z * ay, z * ax - x * az), {0}};
}
static double positive_sweep(double d) {
    d = fmod(d, 2 * PI);
    if (d < 0)
        d += 2 * PI;
    return d <= 1e-12 ? 2 * PI : d;
}
bool dxf_bulge(V a, V b, double bulge, V *center, double *radius, double *start, double *sweep) {
    V span0 = sub(b, a);
    if (fabs(bulge) < 1e-9 || length(span0) < 1e-9)
        return false;
    *center = add(mul(add(a, b), .5), mul(perp(span0), (1 / bulge - bulge) * .25));
    *radius = dist(a, *center);
    V arm = sub(a, *center);
    *start = atan2(arm.y, arm.x);
    *sweep = 4 * atan(bulge);
    return true;
}
static void arc_bounds(Bounds *out, V c, double radius, double angle, double sweep) {
    if (sweep < 0) {
        angle += sweep;
        sweep = -sweep;
    }
    include(out, add(c, rotate(v(radius, 0), angle)));
    include(out, add(c, rotate(v(radius, 0), angle + sweep)));
    for (int i = 0; i < 4; i++) {
        double a = i * PI * .5;
        if (positive_sweep(a - angle) <= sweep + 1e-10)
            include(out, add(c, rotate(v(radius, 0), a)));
    }
}
void dxf_bounds(Bounds *out, const DxfItem *item) {
    if (item->kind == IMPORT_CIRCLE || item->kind == IMPORT_ARC) {
        arc_bounds(out, item->anchor, item->radius, item->angle,
                   item->kind == IMPORT_CIRCLE ? 2 * PI : item->sweep);
    } else if (item->kind == IMPORT_PATH) {
        for (int i = 0; i < item->n; i++) {
            DxfVertex vertex = item->v[i];
            include(out, vertex.pos);
            if (vertex.bulge && (item->closed || i + 1 < item->n)) {
                V c;
                double r, a, s;
                if (dxf_bulge(vertex.pos, item->v[(i + 1) % item->n].pos, vertex.bulge, &c, &r, &a, &s))
                    arc_bounds(out, c, r, a, s);
            }
        }
    } else
        include(out, item->anchor);
}

static void store_color(Json *o, const char *key, uint32_t rgb) {
    char value[8];
    snprintf(value, sizeof value, "#%06x", rgb & 0xffffff);
    setstr(o, key, value);
}
static int layer_index(Decoder *d, const char *name) {
    Json *a = d->file->layers;
    unsigned h = 0;
    if (!*name)
        name = "0";
    if (strlen(name) > 480) {
        d->failed = true;
        return 0;
    }
    for (const char *s = name; *s; s++)
        h = (h ^ (unsigned char)*s) * 16777619u;
    h %= COUNT(d->layer_hash);
    while (d->layer_hash[h]) {
        int index = d->layer_hash[h] - 1;
        if (is(at(a, index), "name", name))
            return index;
        h = (h + 1) % COUNT(d->layer_hash);
    }
    if (count(a) >= IMPORT_LAYER_LIMIT) {
        d->failed = true;
        return 0;
    }
    Json *l = push(a, node(OBJECT));
    setstr(l, "name", name);
    setstr(l, "color", "#1f1f1f");
    setbool(l, "on", true);
    d->layer_hash[h] = count(a);
    return count(a) - 1;
}
static const char *dash_style(Decoder *d, const char *name) {
    char key[256];
    int n = 0;
    while (name[n] && n < COUNT(key) - 1) {
        key[n] = (char)toupper((unsigned char)name[n]);
        ++n;
    }
    key[n] = 0;
    if (!n || SAME(key, "CONTINUOUS") || SAME(key, "BYLAYER") || SAME(key, "BYBLOCK"))
        return "";
    if (strstr(key, "HIDDEN"))
        return "hidden";
    if (strstr(key, "CENTER") || strstr(key, "CENTRE") || strstr(key, "PHANTOM") || strstr(key, "DASHDOT") ||
        strstr(key, "DIVIDE"))
        return "center";
    if (strstr(key, "DOT"))
        return "dot";
    if (strstr(key, "DASH") || flag(d->linetypes, key))
        return "dashed";
    return "";
}
static uint32_t true_rgb(Rec r) {
    return (uint32_t)clamp(value_at(r, 420), 0, 16777215);
}
static void table_entry(Decoder *d, Rec r) {
    const char *name = token(r, 2);
    if (!*name)
        return;
    if (entity(r, "LAYER")) {
        int index = layer_index(d, name);
        if (d->failed)
            return;
        Json *l = at(d->file->layers, index);
        int aci = integer(r, 62, 7), lw = integer(r, 370, -3);
        store_color(l, "color", field_value(r, 420) ? true_rgb(r) : cad_aci(aci));
        setbool(l, "on", aci >= 0);
        setbool(l, "frozen", (integer(r, 70, 0) & 1) != 0);
        setstr(l, "ltype", token(r, 6));
        if (lw >= 0)
            setnum(l, "lw", lw);
    } else if (entity(r, "LTYPE")) {
        if (count(d->linetypes) >= IMPORT_LAYER_LIMIT || strlen(name) > 255)
            return;
        for (int i = 0; i < r.n; i++)
            if (r.p[i].code == 49 && real_value(r.p[i].value, 0) < 0) {
                char key[256];
                for (int j = 0;; j++) {
                    key[j] = (char)toupper((unsigned char)name[j]);
                    if (!key[j])
                        break;
                }
                setbool(d->linetypes, key, true);
                break;
            }
    }
}
static void read_header(Decoder *d, Rec r) {
    const char *key = "";
    for (int i = 0; i < r.n; i++) {
        Pair item = r.p[i];
        if (item.code == 9)
            key = item.value;
        else if (item.code == 70) {
            int x = (int)clamp(real_value(item.value, 0), 0, 10000);
            if (!_stricmp(key, "$INSUNITS"))
                d->file->units = x;
            else if (!_stricmp(key, "$MEASUREMENT"))
                d->file->measurement = x;
        } else if (item.code == 1 && !_stricmp(key, "$ACADVER"))
            snprintf(d->file->version, sizeof d->file->version, "%s", item.value);
    }
}
static int by_block(const void *a, const void *b) {
    return _stricmp(((const Block *)a)->name, ((const Block *)b)->name);
}
static bool scan_file(Decoder *d, int *first, int *end) {
    *first = *end = 0;
    bool section = false;
    int cap = 0;
    for (int i = 0; i < d->nr && !d->failed; i++) {
        Rec r = d->rec[i];
        if (!entity(r, "SECTION"))
            continue;
        section = true;
        const char *name = token(r, 2);
        int from = i + 1;
        while (i + 1 < d->nr && !entity(d->rec[i + 1], "ENDSEC") && !entity(d->rec[i + 1], "SECTION") &&
               !entity(d->rec[i + 1], "EOF"))
            i++;
        // Unset extents in HEADER and paper-space LAYOUT objects use +/-1e20.
        // Bound geometry where it is defined, before any block transforms.
        if (!_stricmp(name, "ENTITIES") || !_stricmp(name, "BLOCKS")) {
            for (int k = from; k <= i; k++) {
                Rec item = d->rec[k];
                for (int j = 0; j < item.n; j++) {
                    int key = item.p[j].code;
                    if (((key >= 10 && key <= 59) || (key >= 110 && key <= 149) ||
                         (key >= 210 && key <= 239)) &&
                        !isfinite(real_value(item.p[j].value, NAN)))
                        return false;
                }
            }
        }
        if (!_stricmp(name, "HEADER"))
            read_header(d, r);
        else if (!_stricmp(name, "TABLES")) {
            for (int k = from; k <= i && !d->failed; k++)
                table_entry(d, d->rec[k]);
        } else if (!_stricmp(name, "BLOCKS")) {
            for (int k = from; k <= i; k++) {
                Rec head = d->rec[k];
                if (!entity(head, "BLOCK"))
                    continue;
                int start = k + 1;
                while (k <= i && !entity(d->rec[k], "ENDBLK"))
                    k++;
                const char *key = token(head, 2);
                if (!*key)
                    key = token(head, 3);
                if (!*key || (integer(head, 70, 0) & 4))
                    continue;
                if (d->nb >= MAX_BLOCKS)
                    return false;
                if (d->nb == cap) {
                    cap = cap ? cap * 2 : 16;
                    d->blocks = resize(d->blocks, (size_t)cap * sizeof *d->blocks);
                }
                d->blocks[d->nb++] = (Block){key, position(head, 10), start, k};
            }
        } else if (!_stricmp(name, "ENTITIES")) {
            *first = from;
            *end = i + 1;
        }
    }
    if (d->nb > 1)
        qsort(d->blocks, d->nb, sizeof *d->blocks, by_block);
    Json *layers = d->file->layers;
    EACH (layers, i) {
        Json *l = at(layers, i);
        const char *dash = dash_style(d, text(l, "ltype"));
        if (*dash)
            setstr(l, "dash", dash);
    }
    return section && !d->failed;
}
static DxfItem style_item(Decoder *d, Rec r, Instance ctx) {
    const char *name = token(r, 8), *line = token(r, 6);
    int layer = ctx.depth && (!*name || SAME(name, "0")) ? ctx.layer : layer_index(d, name);
    Json *l = at(d->file->layers, layer);
    int aci = integer(r, 62, 256), lw = integer(r, 370, -1);
    uint32_t rgb = color(text(l, "color"), 0x1f1f1f);
    if (field_value(r, 420))
        rgb = true_rgb(r);
    else if (!aci && ctx.depth)
        rgb = ctx.color;
    else if (aci && aci != 256)
        rgb = cad_aci(aci);
    const char *dash = !_stricmp(line, "BYBLOCK") ? ctx.dash : dash_style(d, line);
    return (DxfItem){
        .layer = layer, .rgb = rgb, .dash = dash ? dash : "", .weight = lw == -2 ? ctx.weight : lw};
}
static void dispose_item(DxfItem *e) {
    free(e->v);
    e->v = NULL;
    free(e->label);
    e->label = NULL;
}
void free_dxf(DxfFile *f) {
    if (!f)
        return;
    for (int i = 0; i < f->count; i++)
        dispose_item(f->items + i);
    free(f->items);
    drop(f->layers);
    free(f);
}
static void emit_item(Decoder *d, DxfItem e) {
    DxfFile *f = d->file;
    size_t bytes = e.label ? strlen(e.label) : 0;
    if (e.kind == IMPORT_PATH && e.n < 2) {
        dispose_item(&e);
        return;
    }
    Bounds box = {0};
    dxf_bounds(&box, &e);
    if (d->failed || !box.valid ||
        !isfinite(box.hi.x + box.hi.y + box.lo.x + box.lo.y + e.radius + e.angle + e.height) ||
        length(box.hi) > 1e12 || length(box.lo) > 1e12 || f->count >= MAX_ITEMS ||
        (size_t)e.n > MAX_VERTICES - f->points || bytes > MAX_LABEL_BYTES - f->text_bytes) {
        d->failed = true;
        dispose_item(&e);
        return;
    }
    if (f->count == f->capacity) {
        f->capacity = f->capacity ? f->capacity * 2 : 256;
        if (f->capacity > MAX_ITEMS)
            f->capacity = MAX_ITEMS;
        f->items = resize(f->items, (size_t)f->capacity * sizeof *f->items);
    }
    f->items[f->count++] = e;
    f->points += e.n;
    f->text_bytes += bytes;
    include(&f->extent, box.lo);
    include(&f->extent, box.hi);
    Json *l = at(f->layers, e.layer), *n = get(l, "count");
    if (!n)
        setnum(l, "count", 1);
    else
        update_number(n, n->number + 1);
}

static bool spend(Decoder *d, int n) {
    if (n > d->budget)
        d->failed = true;
    else
        d->budget -= n;
    return !d->failed;
}
static double norm_angle(double a) {
    a = fmod(a, 2 * PI);
    if (a < 0)
        a += 2 * PI;
    return a >= 2 * PI - 1e-12 ? 0 : a;
}
static double direction_of(V p) {
    return norm_angle(atan2(p.y, p.x));
}
static bool same_pos(V a, V b) {
    return fabs(a.x - b.x) < 1e-9 && fabs(a.y - b.y) < 1e-9;
}
static void append_vertex(Decoder *d, DxfItem *e, DxfVertex vertex, bool unique) {
    if (d->failed)
        return;
    if (unique && e->n && same_pos(e->v[e->n - 1].pos, vertex.pos)) {
        e->v[e->n - 1].bulge = vertex.bulge;
        return;
    }
    if (e->n >= MAX_VERTICES || !spend(d, 1)) {
        d->failed = true;
        return;
    }
    if (!e->n || !(e->n & (e->n - 1)))
        e->v = resize(e->v, (size_t)(e->n ? e->n * 2 : 1) * sizeof *e->v);
    e->v[e->n++] = vertex;
}
static void add_pos(Decoder *d, DxfItem *e, V pos) {
    append_vertex(d, e, (DxfVertex){.pos = pos}, true);
}
static void flatten_path(Decoder *d, DxfItem *e) {
    DxfItem flat = {0};
    for (int i = 0; i < e->n && !d->failed; i++) {
        DxfVertex a = e->v[i], b = e->v[(i + 1) % e->n];
        append_vertex(d, &flat, (DxfVertex){a.pos, a.z, 0}, false);
        V c;
        double rad, start, sweep;
        if ((i + 1 < e->n || e->closed) && dxf_bulge(a.pos, b.pos, a.bulge, &c, &rad, &start, &sweep)) {
            int n = (int)fmax(2, ceil(fabs(sweep) * 24 / PI));
            for (int k = 1; k < n; k++) {
                V pt0 = add(c, rotate(v(rad, 0), start + sweep * k / n));
                append_vertex(d, &flat, (DxfVertex){pt0, a.z + (b.z - a.z) * k / n, 0}, false);
            }
        }
    }
    free(e->v);
    e->v = flat.v;
    e->n = flat.n;
}
static void transform_path(Decoder *d, DxfItem *e, Map2 m) {
    if (!similarity(m))
        for (int i = 0; i < e->n; i++)
            if (e->v[i].bulge) {
                flatten_path(d, e);
                break;
            }
    bool reversed = cross(m.u, m.v) < 0;
    for (int i = 0; i < e->n; i++) {
        e->v[i].pos = map_pos(m, e->v[i].pos);
        if (reversed)
            e->v[i].bulge = -e->v[i].bulge;
    }
}
static void conic(Decoder *d, DxfItem e, Rec r, Map2 m) {
    bool ellipse = entity(r, "ELLIPSE"), arc = entity(r, "ARC");
    V c = position(r, 10), major = ellipse ? position(r, 11) : v(value_at(r, 40), 0);
    double ratio = ellipse ? value_or(r, 40, 1) : 1, scale = similarity(m);
    if (length(major) < 1e-12 || ratio <= 0 || (!ellipse && major.x <= 0)) {
        d->file->skipped++;
        return;
    }
    V minor = mul(perp(major), ellipse && value_or(r, 230, 1) < 0 ? -ratio : ratio);
    double start = ellipse ? value_at(r, 41)
                   : arc   ? value_at(r, 50) * PI / 180
                           : 0,
           end = ellipse ? value_or(r, 42, 2 * PI)
                 : arc   ? value_at(r, 51) * PI / 180
                         : 2 * PI;
    double sweep = positive_sweep(end - start);
    e.anchor = map_pos(m, c);
    e.radius = length(map_dir(m, major));
    if (!ellipse && scale > 0) {
        e.kind = arc ? IMPORT_ARC : IMPORT_CIRCLE;
        if (arc) {
            e.sweep = sweep;
            e.angle = direction_of(map_dir(m, rotate(major, cross(m.u, m.v) < 0 ? end : start)));
        }
    } else {
        e.closed = !arc && sweep >= 2 * PI - 1e-6;
        if (e.closed) {
            start = 0;
            sweep = 2 * PI;
            if (scale > 0) {
                e.ellipse = true;
                e.angle = direction_of(map_dir(m, major));
                e.height = length(map_dir(m, minor));
            }
        }
        int n = (int)fmax(ellipse ? 8 : 4, ceil(sweep * 36 / PI - 1e-12));
        e.n = n + !e.closed;
        e.v = resize(NULL, (size_t)e.n * sizeof *e.v);
        for (int k = 0; k < e.n; k++) {
            double a = start + sweep * k / n;
            V point = add(c, add(mul(major, cos(a)), mul(minor, sin(a))));
            e.v[k] = (DxfVertex){.pos = map_pos(m, point)};
        }
    }
    emit_item(d, e);
}
static bool upright(Rec r) {
    return value_or(r, 230, 1) > 0 && fabs(value_at(r, 210)) < 1e-9 && fabs(value_at(r, 220)) < 1e-9;
}
static void lightweight_path(Decoder *d, DxfItem e, Rec r, Instance ctx, bool leader) {
    e.closed = !leader && (integer(r, 70, 0) & 1);
    DxfVertex a = {0};
    bool pending = false;
    double z = !ctx.depth && !leader && upright(r) ? value_at(r, 38) : 0;
    for (int i = 0; i < r.n && !d->failed; i++) {
        Pair p = r.p[i];
        if (p.code == 10) {
            if (pending)
                append_vertex(d, &e, a, !leader);
            a = (DxfVertex){v(real_value(p.value, 0), 0), z, 0};
            pending = true;
        } else if (p.code == 20)
            a.pos.y = real_value(p.value, 0);
        else if (!leader && p.code == 42)
            a.bulge = real_value(p.value, 0);
    }
    if (pending)
        append_vertex(d, &e, a, !leader);
    transform_path(d, &e, leader ? ctx.map : composition(ctx.map, extrusion(r)));
    emit_item(d, e);
}
static bool mesh_face(Rec r) {
    int vf = integer(r, 70, 0);
    return (vf & 128) && !(vf & 64);
}
static void poly_mesh(Decoder *d, DxfItem style, Rec r, Instance ctx, int flags, int start, int end) {
    DxfItem verts = {0};
    style.mesh = !ctx.depth;
    for (int i = start; i < end && !d->failed; i++) {
        Rec vtx = d->rec[i];
        if (!((flags & 64) && mesh_face(vtx)))
            append_vertex(d, &verts,
                          (DxfVertex){map_pos(ctx.map, position(vtx, 10)), ctx.depth ? 0 : value_at(vtx, 30)},
                          false);
    }
    if (flags & 64) {
        for (int i = start; i < end && !d->failed; i++) {
            Rec face = d->rec[i];
            if (!mesh_face(face))
                continue;
            DxfItem e = style;
            e.closed = true;
            for (int j = 71; j <= 74; j++) {
                int index = abs(integer(face, j, 0)) - 1;
                if (index >= 0 && index < verts.n)
                    append_vertex(d, &e, verts.v[index], false);
            }
            emit_item(d, e);
        }
    } else if (verts.n) {
        int cols = (int)clamp(integer(r, 72, 1), 1, verts.n);
        int rows = (int)clamp(integer(r, 71, 1), 1, (verts.n + cols - 1) / cols);
        for (int k = 0; k < rows + cols && !d->failed; k++) {
            bool row = k < rows;
            DxfItem e = style;
            e.closed = (flags & (row ? 32 : 1)) != 0;
            for (int i = 0; i < (row ? cols : rows); i++) {
                int j = row ? k * cols + i : i * cols + (k - rows);
                if (j >= verts.n)
                    break;
                append_vertex(d, &e, verts.v[j], false);
            }
            emit_item(d, e);
        }
    }
    dispose_item(&verts);
}
static void polyline(Decoder *d, DxfItem e, Rec r, Instance ctx, int start, int end) {
    int flags = integer(r, 70, 0);
    if (flags & (16 | 64)) {
        poly_mesh(d, e, r, ctx, flags, start, end);
        return;
    }
    bool poly3d = (flags & 8) != 0;
    double elev = !ctx.depth && upright(r) ? value_at(r, 30) : 0;
    e.closed = (flags & 1) != 0;
    for (int i = start; i < end && !d->failed; i++) {
        Rec vr = d->rec[i];
        if (integer(vr, 70, 0) & 16)
            continue;
        double z = !ctx.depth && poly3d ? value_at(vr, 30) : elev;
        append_vertex(d, &e, (DxfVertex){position(vr, 10), z, poly3d ? 0 : value_at(vr, 42)}, true);
    }
    transform_path(d, &e, poly3d ? ctx.map : composition(ctx.map, extrusion(r)));
    emit_item(d, e);
}
static void solid_face(Decoder *d, DxfItem e, Rec r, Instance ctx) {
    Map2 m = ctx.map;
    e.fill = !entity(r, "3DFACE");
    e.mesh = !ctx.depth && !e.fill;
    e.closed = true;
    /* Two corners of a vertical face may coincide in plan. Only the repeated
       final corner is DXF's marker for a triangular face. */
    bool fourth = field_value(r, 13) && (!same_pos(position(r, 12), position(r, 13)) ||
                                         (e.mesh && field_value(r, 33) && value_at(r, 32) != value_at(r, 33)));
    int keys[4] = {10, 11, e.fill && fourth ? 13 : 12, e.fill ? 12 : 13};
    for (int i = 0; i < 3 + fourth; i++)
        append_vertex(d, &e, (DxfVertex){position(r, keys[i]), e.mesh ? value_at(r, keys[i] + 20) : 0}, false);
    transform_path(d, &e, e.fill ? composition(m, extrusion(r)) : m);
    emit_item(d, e);
}

/* Work in UTF-16 so pairs of DXF Unicode escapes survive as one character. */
static int hex_digit(wchar_t c) {
    if (c >= L'0' && c <= L'9')
        return c - L'0';
    if (c >= L'A' && c <= L'F')
        return c - L'A' + 10;
    if (c >= L'a' && c <= L'f')
        return c - L'a' + 10;
    return -1;
}
static void decode_codes(wchar_t *s, bool label) {
    wchar_t *out = s;
    while (*s) {
        if (*s == L'\\' && s[1] == 'U' && s[2] == '+') {
            int code = 0, i = 3;
            for (; i <= 6; i++) {
                int x = hex_digit(s[i]);
                if (x < 0)
                    break;
                code = code * 16 + x;
            }
            if (i == 7) {
                *out++ = (wchar_t)(code ? code : 0xfffd);
                s += 7;
                continue;
            }
        }
        if (label && *s == '%' && s[1] == '%' && s[2]) {
            wchar_t c = s[2];
            if (wcschr(L"dDpPcC%", c)) {
                *out++ = c == '%'                 ? L'%'
                         : (c == 'p' || c == 'P') ? L'\x00b1'
                         : (c == 'd' || c == 'D') ? L'\x00b0'
                                                  : L'\x2300';
                s += 3;
                continue;
            }
            if (wcschr(L"uUoOkK", c)) {
                s += 3;
                continue;
            }
            if (c >= '0' && c <= '9' && s[3] >= '0' && s[3] <= '9' && s[4] >= '0' && s[4] <= '9') {
                int code = 100 * (c - '0') + 10 * (s[3] - '0') + s[4] - '0';
                *out++ = (wchar_t)(code ? code : 0xfffd);
                s += 5;
                continue;
            }
        }
        *out++ = *s++;
    }
    *out = 0;
}
static bool white(wchar_t c) {
    return c == ' ' || c == '\t' || c == '\r';
}
static void strip_mtext(wchar_t *s) {
    wchar_t *start = s, *out = s, *end = NULL;
    while (*s) {
        if (*s == '{' || *s == '}') {
            s++;
            continue;
        }
        if (*s == '\\' && s[1]) {
            wchar_t key = s[1];
            if (wcschr(L"\\{}~", key)) {
                *out++ = key == '~' ? ' ' : key;
                s += 2;
                continue;
            }
            if (wcschr(L"PNX", key)) {
                while (out > start && white(out[-1]))
                    out--;
                if (out > start)
                    *out++ = '\n';
                s += 2;
                continue;
            }
            if (wcschr(L"LlOoKk", key)) {
                s += 2;
                continue;
            }
            if (wcschr(L"ACcFfHQTWpS", key)) {
                if (!end || end < s)
                    end = wcschr(s, ';');
                if (end && end > s) {
                    if (key == 'S') {
                        s += 2;
                        while (s < end && white(*s))
                            s++;
                        while (s < end && !wcschr(L"^/#", *s))
                            *out++ = *s++;
                        if (s < end) {
                            while (out > start && white(out[-1]))
                                out--;
                            *out++ = '/';
                            s++;
                            while (s < end && white(*s))
                                s++;
                            while (s < end)
                                *out++ = *s++;
                            while (out > start && white(out[-1]))
                                out--;
                        }
                    }
                    s = end + 1;
                    end = NULL;
                    continue;
                }
                end = s + wcslen(s);
                *out++ = *s++;
                while (*s)
                    *out++ = *s++;
                break;
            }
        }
        *out++ = *s++;
    }
    while (out > start && (white(out[-1]) || out[-1] == '\n'))
        out--;
    *out = 0;
}
static void wrap_label(wchar_t *s, int limit) {
    if (limit < 4)
        return;
    wchar_t *line = s, *space = NULL;
    for (; *s; s++) {
        if (*s == '\n') {
            line = s + 1;
            space = NULL;
        } else if (*s == ' ')
            space = s;
        else if (space && space > line && s - line >= limit) {
            *space = '\n';
            line = space + 1;
            space = NULL;
        }
    }
}
static char *label_value(Decoder *d, Rec r, bool multi, double height) {
    const char *last = token(r, 1);
    size_t bytes = strlen(last);
    if (multi)
        for (int i = 0; i < r.n; i++)
            if (r.p[i].code == 3)
                bytes += strlen(r.p[i].value);
    if (!bytes)
        return NULL;
    if (bytes > MAX_LABEL || !spend(d, (int)bytes)) {
        d->failed = true;
        return NULL;
    }
    char *raw = resize(NULL, bytes + 1), *q = raw;
    if (multi)
        for (int i = 0; i < r.n; i++)
            if (r.p[i].code == 3) {
                size_t n = strlen(r.p[i].value);
                memcpy(q, r.p[i].value, n);
                q += n;
            }
    memcpy(q, last, strlen(last) + 1);
    wchar_t *w = resize(NULL, (bytes + 1) * sizeof *w);
    wide(w, (int)bytes + 1, raw);
    free(raw);
    decode_codes(w, true);
    if (multi) {
        strip_mtext(w);
        if (height > 0)
            wrap_label(w, (int)clamp(value_at(r, 41) / (height * .62), 0, MAX_LABEL));
    }
    int size = WideCharToMultiByte(CP_UTF8, 0, w, -1, NULL, 0, NULL, NULL);
    char *value = NULL;
    if (size > 1 && w[wcsspn(w, L" \r\n\t")]) {
        value = resize(NULL, (size_t)size);
        WideCharToMultiByte(CP_UTF8, 0, w, -1, value, size, NULL, NULL);
    }
    free(w);
    return value;
}
static void text_entity(Decoder *d, DxfItem e, Rec r, Map2 m) {
    bool multi = entity(r, "MTEXT");
    if (entity(r, "ATTRIB") && (integer(r, 70, 0) & 1))
        return;
    double h = value_or(r, 40, 1), a = value_at(r, 50) * PI / 180;
    e.label = label_value(d, r, multi, h);
    if (!e.label)
        return;
    e.kind = IMPORT_LABEL;
    V pivot = position(r, 10);
    if (multi) {
        int attachment = (int)clamp(integer(r, 71, 1), 1, 9) - 1;
        e.align = attachment % 3;
        e.baseline = 2 - attachment / 3;
        if (field_value(r, 11))
            a = atan2(value_at(r, 21), value_at(r, 11));
    } else {
        int horizontal = integer(r, 72, 0), vertical = integer(r, 73, 0);
        if ((horizontal || vertical) && horizontal != 3 && horizontal != 5 && field_value(r, 11))
            pivot = position(r, 11);
        e.align = horizontal == 1 || horizontal == 4 ? 1 : horizontal == 2 ? 2 : 0;
        e.baseline = horizontal == 4 || vertical == 2 ? 1 : vertical == 3 ? 2 : 0;
        m = composition(m, extrusion(r));
    }
    V dir = v(cos(a), sin(a));
    e.anchor = map_pos(m, pivot);
    e.angle = direction_of(map_dir(m, dir));
    double scale = length(map_dir(m, perp(dir)));
    e.height = h > 0 ? h * (scale > 0 ? scale : 1) : 1;
    emit_item(d, e);
}

/* Evaluate rational splines in homogeneous coordinates with de Boor's algorithm.
   Control vertices here use z as the weight, not a survey elevation. */
static void sample_spline(Decoder *d, DxfItem *out, DxfItem ctrl, int degree, const double *knots, int nk,
                          int limit, bool unique) {
    if (degree < 1 || degree > 32 || ctrl.n <= degree || nk != ctrl.n + degree + 1 ||
        knots[ctrl.n] <= knots[degree]) {
        for (int i = 0; i < ctrl.n; i++)
            append_vertex(d, out, (DxfVertex){.pos = ctrl.v[i].pos}, unique);
        return;
    }
    int n = (int)clamp(ctrl.n * 8, 16, limit);
    if (!spend(d, (n + 1) * degree * (degree + 1) / 2))
        return;
    double start = knots[degree], dt = knots[ctrl.n] - start;
    int k = degree;
    for (int s = 0; s <= n && !d->failed; s++) {
        // Evaluate the last parameter in the final nonempty span. An
        // epsilon offset leaves a tiny stray edge against the next line.
        double t = s == n ? knots[ctrl.n] : start + dt * s / n;
        while (k < ctrl.n - 1 && knots[k + 1] <= t && knots[k + 1] < knots[ctrl.n])
            k++;
        V coords[33];
        double w[33];
        for (int j = 0; j <= degree; j++) {
            DxfVertex vertex = ctrl.v[k - degree + j];
            w[j] = vertex.z;
            coords[j] = mul(vertex.pos, w[j]);
        }
        for (int step = 1; step <= degree; step++) {
            for (int j = degree; j >= step; j--) {
                int i = k - degree + j;
                double delta = knots[i + degree - step + 1] - knots[i], u = delta ? (t - knots[i]) / delta : 0;
                coords[j] = add(mul(coords[j - 1], 1 - u), mul(coords[j], u));
                w[j] = (1 - u) * w[j - 1] + u * w[j];
            }
        }
        V point = mul(coords[degree], w[degree] ? 1 / w[degree] : 1);
        append_vertex(d, out, (DxfVertex){.pos = point}, unique);
    }
}
static void sample_fit_points(Decoder *d, DxfItem *out, DxfItem fit) {
    if (fit.n < 3) {
        for (int i = 0; i < fit.n; i++)
            add_pos(d, out, fit.v[i].pos);
        return;
    }
    add_pos(d, out, fit.v[0].pos);
    for (int i = 0; i + 1 < fit.n && !d->failed; i++) {
        V a = fit.v[i ? i - 1 : 0].pos, b = fit.v[i].pos, c = fit.v[i + 1].pos,
          end = fit.v[i + 2 < fit.n ? i + 2 : i + 1].pos;
        for (int s = 1; s <= 8; s++) {
            double t = s / 8., t2 = t * t, t3 = t2 * t;
            V pos = add(add(mul(a, -t + 2 * t2 - t3), mul(b, 2 - 5 * t2 + 3 * t3)),
                        add(mul(c, t + 4 * t2 - 3 * t3), mul(end, -t2 + t3)));
            append_vertex(d, out, (DxfVertex){.pos = mul(pos, .5)}, false);
        }
    }
}
static void spline_entity(Decoder *d, DxfItem e, Rec r, Map2 m) {
    DxfItem ctrl = {0}, fit = {0};
    int degree = integer(r, 71, 3), nk = 0, nw = 0;
    double *values = resize(NULL, (size_t)(r.n + 1) * sizeof *values);
    for (int i = 0; i < r.n && !d->failed; i++) {
        Pair p = r.p[i];
        if (p.code == 10 || p.code == 11)
            append_vertex(d, p.code == 10 ? &ctrl : &fit, (DxfVertex){v(real_value(p.value, 0), 0), 1, 0},
                          false);
        else if (p.code == 20 && ctrl.n)
            ctrl.v[ctrl.n - 1].pos.y = real_value(p.value, 0);
        else if (p.code == 21 && fit.n)
            fit.v[fit.n - 1].pos.y = real_value(p.value, 0);
        else if (p.code == 40)
            values[nk++] = real_value(p.value, 0);
        else if (p.code == 41)
            values[r.n - 1 - nw++] = real_value(p.value, 1);
    }
    if (nw == ctrl.n)
        for (int i = 0; i < ctrl.n; i++)
            ctrl.v[i].z = values[r.n - 1 - i];
    e.closed = (integer(r, 70, 0) & 1) != 0;
    if (fit.n >= 2 && (degree < 1 || degree > 32 || ctrl.n <= degree || nk != ctrl.n + degree + 1))
        sample_fit_points(d, &e, fit);
    else
        sample_spline(d, &e, ctrl, degree, values, nk, 512, false);
    free(values);
    dispose_item(&fit);
    dispose_item(&ctrl);
    transform_path(d, &e, m);
    emit_item(d, e);
}
typedef struct {
    Pair *p;
    int n;
} Cursor;
static bool next_key(const Cursor *s, int key) {
    return s->n && s->p->code == key;
}
static bool seek_key(Cursor *s, int key) {
    while (s->n && !next_key(s, key)) {
        s->p++;
        s->n--;
    }
    return s->n > 0;
}
static double consume(Cursor *s, int key, double fallback) {
    if (!next_key(s, key))
        return fallback;
    s->n--;
    return real_value((s->p++)->value, fallback);
}
static int qty(Cursor *s, int key) {
    double val = consume(s, key, 0);
    return (int)clamp(val, 0, s->n);
}
static V pair_pos(Cursor *s, int key) {
    double x = consume(s, key, 0);
    return v(x, consume(s, key + 10, 0));
}
static void boundary_spline(Decoder *d, Cursor *s, DxfItem *e) {
    int degree = (int)clamp(consume(s, 94, 3), 1, 33);
    bool rational = consume(s, 73, 0) != 0;
    consume(s, 74, 0);
    int nk = qty(s, 95), nc = qty(s, 96), used = 0;
    double *knots = NULL;
    DxfItem ctrl = {0};
    while (used < nk && next_key(s, 40)) {
        if (!used || !(used & (used - 1)))
            knots = resize(knots, (size_t)(used ? 2 * used : 1) * sizeof *knots);
        knots[used++] = consume(s, 40, 0);
    }
    for (int i = 0; i < nc && next_key(s, 10) && !d->failed; i++) {
        V c = pair_pos(s, 10);
        append_vertex(d, &ctrl, (DxfVertex){c, rational ? consume(s, 42, 1) : 1, 0}, false);
    }
    // DXF 2010+ emits an empty fit point count even for a control-only
    // curve. Older files can go straight to tangents or the next edge.
    // A second code 97 can instead introduce boundary object handles.
    DxfItem fit = {0};
    if (next_key(s, 97) && (real_value(s->p->value, -1) == 0 || (s->n > 1 && s->p[1].code == 11))) {
        int nf = qty(s, 97);
        for (int i = 0; i < nf && next_key(s, 11) && !d->failed; i++)
            append_vertex(d, &fit, (DxfVertex){.pos = pair_pos(s, 11)}, false);
    }
    if (next_key(s, 12))
        pair_pos(s, 12);
    if (next_key(s, 13))
        pair_pos(s, 13);
    if (fit.n >= 2 && (degree > 32 || ctrl.n <= degree || used != ctrl.n + degree + 1))
        sample_fit_points(d, e, fit);
    else
        sample_spline(d, e, ctrl, degree, knots, used, 256, true);
    dispose_item(&fit);
    free(knots);
    dispose_item(&ctrl);
}
static void boundary_arc(Decoder *d, Cursor *s, DxfItem *e, bool ellipse) {
    V c = pair_pos(s, 10);
    V major = ellipse ? pair_pos(s, 11) : v(consume(s, 40, 0), 0);
    double ratio = ellipse ? consume(s, 40, 1) : 1;
    V minor = mul(perp(major), ratio);
    double a = consume(s, 50, 0) * PI / 180;
    double end = consume(s, 51, 0) * PI / 180;
    if (ellipse && ratio > 0) {
        // HATCH stores polar angles. Standalone ELLIPSE uses parameters.
        a = atan2(sin(a), ratio * cos(a));
        end = atan2(sin(end), ratio * cos(end));
    }
    double dir = consume(s, 73, 1) ? 1 : -1;
    double sweep = positive_sweep(end - a);
    int count0 = (int)fmax(ellipse ? 6 : 4, ceil(sweep * 30 / PI - 1e-12));
    for (int i = 0; i <= count0; i++) {
        double t = dir * (a + sweep * i / count0);
        add_pos(d, e, add(c, add(mul(major, cos(t)), mul(minor, sin(t)))));
    }
}
static void boundary(Decoder *d, Cursor *s, DxfItem *e) {
    int flags = (int)clamp(consume(s, 92, 0), 0, 65535);
    e->closed = true;
    if (flags & 2) {
        bool bulges = consume(s, 72, 0) != 0;
        consume(s, 73, 0);
        int n = qty(s, 93);
        for (int i = 0; i < n && next_key(s, 10) && !d->failed; i++) {
            V pos = pair_pos(s, 10);
            double b = bulges ? consume(s, 42, 0) : 0;
            append_vertex(d, e, (DxfVertex){pos, 0, b}, false);
        }
        if (bulges)
            flatten_path(d, e);
    } else {
        int n = qty(s, 93);
        for (int i = 0; i < n && next_key(s, 72) && !d->failed; i++) {
            double type = consume(s, 72, 0);
            if (type == 1) {
                add_pos(d, e, pair_pos(s, 10));
                add_pos(d, e, pair_pos(s, 11));
            } else if (type == 2 || type == 3)
                boundary_arc(d, s, e, type == 3);
            else if (type == 4)
                boundary_spline(d, s, e);
            else
                break;
        }
    }
    if (e->n > 1 && same_pos(e->v[0].pos, e->v[e->n - 1].pos))
        e->n--;
    if (next_key(s, 97)) {
        int n = qty(s, 97);
        for (int i = 0; i < n && next_key(s, 330); i++)
            consume(s, 330, 0);
    }
}

typedef struct {
    DxfItem path;
    Bounds box;
    double area;
    int parent, depth;
} DxfLoop;
static bool in_loop(V p, const DxfLoop *loop) {
    const DxfItem *e = &loop->path;
    bool inside = false;
    for (int i = 0, j = e->n - 1; i < e->n; j = i++) {
        V a = e->v[i].pos, b = e->v[j].pos;
        if ((a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x)
            inside = !inside;
    }
    return inside;
}
static void reverse_path(DxfItem *e) {
    for (int i = 0, j = e->n - 1; i < j; i++, j--) {
        DxfVertex temp = e->v[i];
        e->v[i] = e->v[j];
        e->v[j] = temp;
    }
}
/* Join holes to the nearest outer vertex with a doubled, zero-area edge.
   The resulting contour retains islands under even-odd and winding fills. */
static void bridge_hole(Decoder *d, DxfItem *outer, DxfItem *hole) {
    int n = outer->n + hole->n + 2;
    if (n > MAX_VERTICES || !spend(d, n)) {
        d->failed = true;
        return;
    }
    int best = 0;
    double bestD = INFINITY;
    for (int i = 0; i < outer->n; i++) {
        double distance = dist(outer->v[i].pos, hole->v[0].pos);
        if (distance < bestD) {
            bestD = distance;
            best = i;
        }
    }
    DxfVertex *vtx = resize(outer->v, (size_t)n * sizeof *vtx);
    memmove(vtx + best + hole->n + 2, vtx + best, (size_t)(outer->n - best) * sizeof *vtx);
    memcpy(vtx + best + 1, hole->v, (size_t)hole->n * sizeof *vtx);
    vtx[best + hole->n + 1] = hole->v[0];
    outer->v = vtx;
    outer->n = n;
}
static void emit_hatches(Decoder *d, DxfLoop *loops, int n) {
    if (n > 8192 || !spend(d, n * n)) {
        d->failed = true;
        return;
    }
    for (int i = 0; i < n; i++) {
        DxfLoop *a = &loops[i];
        V probe = a->path.v[0].pos;
        a->parent = -1;
        for (int j = 0; j < n; j++) {
            DxfLoop *b = &loops[j];
            if (fabs(b->area) <= fabs(a->area) || probe.x < b->box.lo.x || probe.x > b->box.hi.x ||
                probe.y < b->box.lo.y || probe.y > b->box.hi.y)
                continue;
            if (!spend(d, b->path.n))
                return;
            if (!in_loop(probe, b))
                continue;
            a->depth++;
            if (a->parent < 0 || fabs(b->area) < fabs(loops[a->parent].area))
                a->parent = j;
        }
    }
    for (int i = 0; i < n && !d->failed; i++) {
        if (loops[i].depth % 2)
            continue;
        DxfItem *outer = &loops[i].path;
        bool has_holes = false;
        for (int j = 0; j < n && !d->failed; j++) {
            if (loops[j].parent != i || !(loops[j].depth % 2))
                continue;
            if (!has_holes && loops[i].area < 0)
                reverse_path(outer);
            has_holes = true;
            if (loops[j].area >= 0)
                reverse_path(&loops[j].path);
            bridge_hole(d, outer, &loops[j].path);
        }
        emit_item(d, *outer);
        outer->v = NULL;
    }
}
static void hatch_entity(Decoder *d, DxfItem style, Rec r, Map2 m) {
    Cursor s = {r.p, r.n};
    if (!seek_key(&s, 91))
        return;
    int paths = qty(&s, 91), n = 0;
    DxfLoop *loops = NULL;
    size_t total = 0;
    for (int i = 0; i < paths && !d->failed && seek_key(&s, 92); i++) {
        DxfItem path = style;
        boundary(d, &s, &path);
        if (path.n < 3 || d->failed) {
            dispose_item(&path);
            continue;
        }
        total += path.n;
        if (total > MAX_VERTICES || n >= 8192) {
            dispose_item(&path);
            d->failed = true;
            break;
        }
        transform_path(d, &path, m);
        if (!n || !(n & (n - 1)))
            loops = resize(loops, (size_t)(n ? 2 * n : 1) * sizeof *loops);
        DxfLoop *loop = &loops[n++];
        *loop = (DxfLoop){.path = path};
        for (int j = 0; j < path.n; j++) {
            include(&loop->box, path.v[j].pos);
            loop->area += cross(path.v[j].pos, path.v[(j + 1) % path.n].pos);
        }
    }
    Rec lines = {"", s.p, s.n};
    bool solid = integer(r, 70, 0) == 1 || !_stricmp(token(r, 2), "SOLID") || integer(lines, 450, 0) == 1;
    double angle = value_or(lines, 53, value_or(lines, 52, 45)) * PI / 180;
    V dir = v(cos(angle), sin(angle));
    double spacing = fabs(cross(dir, v(value_at(lines, 45), value_at(lines, 46))));
    if (!(spacing > 0))
        spacing = fmax(value_or(lines, 41, 1), 1e-6);
    double scale = sqrt(fabs(cross(m.u, m.v)));
    for (int i = 0; i < n; i++) {
        DxfItem *e = &loops[i].path;
        e->fill = solid;
        if (!solid) {
            e->hatch = true;
            e->angle = direction_of(map_dir(m, dir));
            e->spacing = spacing * (scale ? scale : 1);
        }
    }
    if (!d->failed)
        emit_hatches(d, loops, n);
    for (int i = 0; i < n; i++)
        dispose_item(&loops[i].path);
    free(loops);
}
static void expand(Decoder *d, int first, int end, Instance ctx);
static void insert_block(Decoder *d, DxfItem e, Rec r, Instance ctx) {
    Block key = {.name = token(r, 2)};
    const Block *block = d->nb ? bsearch(&key, d->blocks, d->nb, sizeof *d->blocks, by_block) : NULL;
    if (!block || ctx.depth >= MAX_NESTING) {
        d->file->skipped++;
        return;
    }
    for (int i = 0; i < ctx.depth; i++)
        if (d->chain[i] == block) {
            d->file->skipped++;
            return;
        }
    d->chain[ctx.depth] = block;
    Instance child = {ctx.map, e.layer, e.weight, ctx.depth + 1, e.rgb, e.dash};
    if (entity(r, "DIMENSION")) {
        expand(d, block->first, block->end, child);
        return;
    }
    double angle = value_at(r, 50) * PI / 180, sx = value_or(r, 41, 1), sy = value_or(r, 42, 1);
    if (!sx)
        sx = 1;
    if (!sy)
        sy = 1;
    V dir = v(cos(angle), sin(angle));
    Map2 base = composition(composition(ctx.map, extrusion(r)), (Map2){dir, perp(dir), position(r, 10)});
    int cols = (int)clamp(integer(r, 70, 1), 1, 100), rows = (int)clamp(integer(r, 71, 1), 1, 100);
    double dx = value_at(r, 44), dy = value_at(r, 45);
    if (!spend(d, rows * cols))
        return;
    for (int j = 0; j < rows && !d->failed; j++) {
        for (int k = 0; k < cols && !d->failed; k++) {
            V offset = v(k * dx - sx * block->base.x, j * dy - sy * block->base.y);
            child.map = composition(base, (Map2){v(sx, 0), v(0, sy), offset});
            expand(d, block->first, block->end, child);
        }
    }
}
static void expand(Decoder *d, int first, int end, Instance ctx) {
    for (int i = first; i < end && !d->failed; i++) {
        Rec r = d->rec[i];
        if (++d->visits > MAX_VISITS || !spend(d, r.n + 1)) {
            d->failed = true;
            return;
        }
        bool poly = entity(r, "POLYLINE");
        int start = i + 1;
        if (poly)
            while (i + 1 < end && entity(d->rec[i + 1], "VERTEX"))
                if (!spend(d, d->rec[++i].n + 1))
                    return;
        if (entity(r, "SEQEND") || entity(r, "ATTDEF") || integer(r, 60, 0) == 1)
            continue;
        if (!ctx.depth && integer(r, 67, 0) == 1) {
            d->file->skipped++;
            continue;
        }
        DxfItem e = style_item(d, r, ctx);
        if (d->failed)
            return;
        Map2 m = ctx.map;
        if (entity(r, "LINE")) {
            e.v = resize(NULL, 2 * sizeof *e.v);
            e.n = 2;
            for (int k = 0; k < 2; k++)
                e.v[k] = (DxfVertex){map_pos(m, position(r, 10 + k)), ctx.depth ? 0 : value_at(r, 30 + k), 0};
            emit_item(d, e);
        } else if (entity(r, "POINT")) {
            e.kind = IMPORT_POINT;
            e.anchor = map_pos(m, position(r, 10));
            e.z = ctx.depth ? 0 : value_at(r, 30);
            emit_item(d, e);
        } else if (poly)
            polyline(d, e, r, ctx, start, i + 1);
        else if (entity(r, "LWPOLYLINE") || entity(r, "LEADER"))
            lightweight_path(d, e, r, ctx, entity(r, "LEADER"));
        else if (entity(r, "CIRCLE") || entity(r, "ARC"))
            conic(d, e, r, composition(m, extrusion(r)));
        else if (entity(r, "ELLIPSE"))
            conic(d, e, r, m);
        else if (entity(r, "TEXT") || entity(r, "MTEXT") || entity(r, "ATTRIB"))
            text_entity(d, e, r, m);
        else if (entity(r, "3DFACE") || entity(r, "SOLID") || entity(r, "TRACE"))
            solid_face(d, e, r, ctx);
        else if (entity(r, "SPLINE"))
            spline_entity(d, e, r, m);
        else if (entity(r, "HATCH"))
            hatch_entity(d, e, r, composition(m, extrusion(r)));
        else if (entity(r, "INSERT") || entity(r, "DIMENSION"))
            insert_block(d, e, r, ctx);
        else
            d->file->skipped++;
    }
}
DxfFile *parse_dxf(const char *data, size_t size) {
    char *source = drawing_utf8(data, size);
    if (!source)
        return NULL;
    Decoder *d = calloc(1, sizeof *d);
    DxfFile *file = calloc(1, sizeof *file);
    if (!d || !file) {
        free(file);
        free(source);
        free(d);
        return NULL;
    }
    file->layers = node(ARRAY);
    file->measurement = -1;
    d->linetypes = node(OBJECT);
    d->file = file;
    d->budget = 64000000;
    int first, end;
    if (read_records(d, source) && scan_file(d, &first, &end)) {
        int base = layer_index(d, "0");
        expand(d, first, end, (Instance){.map = identity, .layer = base, .weight = -1});
    } else
        d->failed = true;
    if (d->failed || !file->count) {
        free_dxf(file);
        file = NULL;
    }
    free(d->rec);
    free(d->pairs);
    free(d->blocks);
    drop(d->linetypes);
    free(d);
    free(source);
    return file;
}
DxfFile *read_dxf(const wchar_t *path) {
    FILE *stream = _wfopen(path, L"rb");
    if (!stream)
        return NULL;
    int64_t len = _filelengthi64(_fileno(stream));
    char *bytes = len > 0 && len <= LIMIT ? malloc((size_t)len) : NULL;
    DxfFile *result = NULL;
    if (bytes && fread(bytes, 1, (size_t)len, stream) == (size_t)len)
        result = parse_dxf(bytes, (size_t)len);
    free(bytes);
    fclose(stream);
    return result;
}
