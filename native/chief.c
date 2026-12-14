#include "desktop.h"
#include <ctype.h>
#include <io.h>
#include <stdarg.h>

/* Chief's binary records start with CD AB, a type and a byte count which
   includes its own four bytes. All offsets below are relative to the record. */
enum { MAX_RECORDS = 250000, MAX_WALLS = 5000, MAX_ITEMS = 16000, MAX_VERTICES = 100000 };
typedef struct Record Record;
struct Record {
    const BYTE *p;
    int len, type;
    Record *parent, *first, *last, *next;
};
#define CHILDREN(c, r) for (Record *r = (c)->first; r; r = r->next)
typedef struct {
    int lo, hi;
    Record *next;
} Span;
static int offset(Record *c, Record *child) {
    return child ? (int)(child->p - c->p) : c->len;
}
static Span span(Record *c, Record *prior) {
    Record *next = prior ? prior->next : c->first;
    return (Span){prior ? offset(c, prior) + prior->len : 8, offset(c, next), next};
}
#define PARTS(c, s)                                                                                            \
    for (Span s = span(c, NULL); s.lo < (c)->len; s = s.next ? span(c, s.next) : (Span){(c)->len, 0, NULL})
static Record *child_of(Record *c, int type) {
    CHILDREN (c, r)
        if (r->type == type)
            return r;
    return NULL;
}
static unsigned word_at(Record *c, int pos) {
    if (pos < 0 || pos > c->len - 2)
        return 0;
    return (unsigned)c->p[pos] | ((unsigned)c->p[pos + 1] << 8);
}
static uint32_t u32(Record *c, int pos) {
    uint32_t x = 0;
    if (pos >= 0 && pos <= c->len - 4)
        memcpy(&x, c->p + pos, 4);
    return x;
}
static double real_at(Record *c, int pos) {
    double x = NAN;
    if (pos >= 0 && pos <= c->len - 8)
        memcpy(&x, c->p + pos, 8);
    return x;
}
static V pair_at(Record *c, int pos) {
    return v(real_at(c, pos), -real_at(c, pos + 8));
}
static bool within(V p, double range) {
    return fabs(p.x) <= range && fabs(p.y) <= range;
}
static bool between(double n, double lo, double hi) {
    return n >= lo && n <= hi;
}
static bool fraction(double x, int denom, double tolerance) {
    return fabs(x * denom - round(x * denom)) < tolerance;
}
static const char *string_at(Record *r, int p, unsigned limit) {
    uint32_t n = u32(r, p);
    if (!n || n > limit || p + 5 + (int)n > r->len || r->p[p + 4 + n])
        return NULL;
    const BYTE *s = r->p + p + 4;
    for (unsigned i = 0; i < n; i++)
        if (s[i] < 9 || (s[i] > 13 && s[i] < 32) || s[i] > 126)
            return NULL;
    return (const char *)s;
}
static bool contains(const char *s, const char *part) {
    size_t n = strlen(part);
    for (; *s; s++)
        if (!_strnicmp(s, part, n))
            return true;
    return false;
}
static bool matches(const char *s, const char *choices) {
    char pattern[64];
    while (*choices) {
        size_t len = strcspn(choices, "|");
        if (len > 0 && len < sizeof pattern) {
            memcpy(pattern, choices, len);
            pattern[len] = 0;
            char *single = strchr(pattern, '?');
            char *tail = strchr(pattern, '*');
            if (single) {
                *single++ = 0;
                size_t prefix = strlen(pattern);
                for (const char *p = s; *p; p++)
                    if (!_strnicmp(p, pattern, prefix) && p[prefix] &&
                        !_strnicmp(p + prefix + 1, single, strlen(single)))
                        return true;
            } else if (tail) {
                *tail++ = 0;
                size_t prefix = strlen(pattern);
                for (const char *p = s; *p; p++)
                    if (!_strnicmp(p, pattern, prefix) && contains(p + prefix, tail))
                        return true;
            } else if (pattern[0] == '~' && len >= 3 && pattern[len - 1] == '~') {
                pattern[len - 1] = 0;
                for (const char *p = s; *p; p++)
                    if ((p == s || !isalnum((unsigned char)p[-1])) && !_strnicmp(p, pattern + 1, len - 2) &&
                        !isalnum((unsigned char)p[len - 2]))
                        return true;
            } else if (contains(s, pattern))
                return true;
        }
        choices += len;
        if (*choices)
            choices++;
    }
    return false;
}
typedef struct {
    const char *pattern, *name;
} Match;
static const char *classify(const char *s, const Match *rules, const char *fallback) {
    for (; rules->pattern; rules++)
        if (matches(s, rules->pattern))
            return rules->name;
    return fallback;
}
static bool boilerplate(const char *s) {
    const char *skip[] = {"description",
                          "%automatic_description%",
                          "Default",
                          "Default Base Molding",
                          "Arial",
                          "Chief Blueprint",
                          "Tahoma",
                          "Calibri",
                          "Times New Roman",
                          "Copyright",
                          "Chief Architect, Inc.",
                          "Windows-1252",
                          "--N/A--",
                          "PADDLE",
                          "HARDWARE"};
    for (int i = 0; i < COUNT(skip); i++)
        if (SAME(s, skip[i]))
            return true;
    return false;
}
static const char *labels(Record *r, int start, char out[2048]) {
    const char *last = NULL;
    size_t used = 0;
    out[0] = 0;
    for (int i = start; i <= r->len - 6 && used < 1900; i++) {
        const char *s = string_at(r, i, 120);
        if (!s)
            continue;
        size_t n = strlen(s);
        i += (int)n + 4;
        if (n < 2 || *s == '=' || boilerplate(s))
            continue;
        if (used)
            out[used++] = ' ';
        memcpy(out + used, s, n + 1);
        used += n;
        if (r->type == 123) {
            if (!last && n >= 3 && !isdigit((unsigned char)s[0]) && !strchr(s, '%'))
                last = s;
        } else if (!matches(s, "Living Area|Standard Area") && strspn(s, "0123456789 \t'\".,xX/-") != n)
            last = s;
    }
    return last;
}
typedef struct {
    uint32_t ref, count;
    const char *name, *kind, *type;
    double width;
    Record *record;
    int data, stride;
} WallType;
typedef struct {
    Record *record;
    V a, b, start, dir;
    double len;
    WallType *type;
} Wall;
typedef struct {
    Record *record;
    Json *level;
    double z, height;
    int begin, end, start_wall, end_wall;
} Storey;
typedef struct {
    ChiefReport *report;
    Record *records;
    int count, types, nfloors, nwalls, vertices, items;
    unsigned image_bytes;
    WallType *definitions, **custom;
    Json *uses;
    Wall *walls;
    Storey floors[256];
    Json *p;
    V shift;
    double pitch;
    Bounds *bounds;
    bool sheet;
} Chief;
static const wchar_t *too_large = L"This plan exceeds the import limits. Use a smaller .plan file.";
static bool index_records(Chief *c, Record *file, int start) {
    int capacity = file->len / 8 + 1;
    if (capacity > MAX_RECORDS)
        capacity = MAX_RECORDS;
    c->records = resize(NULL, (size_t)capacity * sizeof(Record));
    Record *parent = file;
    for (int i = start; i <= file->len - 8; i++) {
        if (file->p[i] != 0xcd || file->p[i + 1] != 0xab)
            continue;
        while (parent != file && file->p + i >= parent->p + parent->len)
            parent = parent->parent;
        int type = (int)word_at(file, i + 2);
        uint32_t length0 = u32(file, i + 4);
        if (length0 < 4 || length0 > (unsigned)(file->len - i - 4)) {
            if (parent == file && type == 30) {
                c->report->error = L"The .plan file has a truncated floor record.";
                return false;
            }
            continue;
        }
        int len = (int)length0 + 4;
        if (file->p + i + len > parent->p + parent->len)
            continue;
        if (c->count >= capacity) {
            c->report->error = too_large;
            return false;
        }
        Record *r = c->records + c->count++;
        *r = (Record){.p = file->p + i, .len = len, .type = type, .parent = parent};
        if (parent->last)
            parent->last->next = r;
        else
            parent->first = r;
        parent->last = r;
        if (type == 75 && parent->type == 30 && c->report->version == 2994)
            i += len - 1;
        else {
            parent = r;
            i += 7;
        }
    }
    return true;
}

static const struct {
    int code;
    const wchar_t *label;
} categories[] = {{6, L"walls"},          {9, L"doors"},
                  {10, L"windows"},       {15, L"cabinets"},
                  {21, L"electrical"},    {24, L"dimensions"},
                  {25, L"labels"},        {31, L"lines"},
                  {33, L"boxes"},         {38, L"page boundaries"},
                  {46, L"stair flights"}, {47, L"landings"},
                  {48, L"leaders"},       {50, L"roof planes"},
                  {52, L"CAD outlines"},  {55, L"mulled windows"},
                  {67, L"markers"},       {75, L"pictures"},
                  {79, L"sheet details"}, {93, L"moldings"},
                  {123, L"fixtures"},     {320, L"notes"},
                  {-1, L"other records"}};
static void skipped(Chief *c, int code) {
    int i = 0;
    while (i < COUNT(categories) - 1 && categories[i].code != code)
        i++;
    c->report->omitted[i]++;
    c->report->skipped++;
}
static double guess_width(const char *name) {
    if (matches(name, "divider|invisible"))
        return .5;
    if (contains(name, "glass"))
        return .5;
    if (matches(name, "railing|fence"))
        return 3.5;
    const char *sizes[] = {"brick", "siding", "stucco", "interior", "fire"};
    for (int i = 0; i < COUNT(sizes); i++) {
        for (const char *s = name; *s; s++) {
            if (_strnicmp(s, sizes[i], strlen(sizes[i])))
                continue;
            if (strchr(s, '6'))
                return i ? 6.5 : 10.4475;
            if (strchr(s, '4'))
                return i ? 4.5 : 8.4475;
            break;
        }
    }
    for (const char *s = name; *s; s++) {
        if (!isdigit((unsigned char)*s))
            continue;
        char *end;
        double width = strtod(s, &end);
        while (isspace((unsigned char)*end))
            end++;
        if (*end == '"' && between(width, .1, 48))
            return width;
        s = end - 1;
    }
    return 4.5;
}
static int by_ref(const void *a, const void *b) {
    uint32_t x = ((const WallType *)a)->ref, y = ((const WallType *)b)->ref;
    return (x > y) - (x < y);
}
static void wall_types(Chief *c, Record *file) {
    for (int i = 0; i < c->count; i++) {
        Record *r = c->records + i;
        if (r->type != 215)
            continue;
        int off = offset(file, r);
        const char *name = string_at(r, 8, 120);
        if (!name || off < 8 || u32(file, off - 4))
            continue;
        int pos = 13 + (int)strlen(name), bytes = r->len - pos;
        uint32_t n = u32(r, pos);
        if (bytes < 8)
            continue;
        WallType t = {.ref = u32(file, off - 8),
                      .width = NAN,
                      .name = name,
                      .record = r,
                      .count = n,
                      .data = pos + 4,
                      .kind = "wall"};
        if (n >= 2 && n <= 32 && (bytes - 55) % (int)n == 0) {
            int stride = (bytes - 55) / (int)n;
            if (stride >= 40 && stride <= 1024) {
                double prev = real_at(r, t.data);
                bool valid = prev == 0;
                for (int k = 1; k < (int)n; k++) {
                    double value = real_at(r, t.data + k * stride);
                    valid = valid && value - prev >= .0000005 && value <= 48;
                    prev = value;
                }
                if (valid)
                    t.stride = stride;
                if (between(prev, 0, 48))
                    t.width = prev;
            }
        }
        if (!isfinite(t.width))
            t.width = guess_width(name);
        if (matches(name, "divider|invisible")) {
            t.kind = "divider";
            t.width = .5;
        } else if (matches(name, "railing|fence")) {
            t.kind = "railing";
            t.type = "railing";
            if (t.width <= .5)
                t.width = 3.5;
        } else if (contains(name, "glass")) {
            t.type = "glass-wall";
            if (t.width <= .1)
                t.width = .5;
        } else if (matches(name, "foundation|concrete|cmu|block|footing|stem wall"))
            t.kind = "foundation";
        if (c->types % 64 == 0)
            c->definitions = resize(c->definitions, ((size_t)c->types + 64) * sizeof(WallType));
        c->definitions[c->types++] = t;
    }
    if (c->types)
        qsort(c->definitions, (size_t)c->types, sizeof(WallType), by_ref);
}
static WallType *lookup(Chief *c, uint32_t ref) {
    WallType key = {.ref = ref};
    return c->types ? bsearch(&key, c->definitions, (size_t)c->types, sizeof(WallType), by_ref) : NULL;
}
static WallType *wall_type(Chief *c, Record *wall, Record *line) {
    Record *surf = child_of(wall, 93);
    if (!surf)
        return NULL;
    int begin = offset(wall, line) + line->len, end = offset(wall, surf);
    for (unsigned n = 1; n < 32; n++) {
        int p = end - 185 - 190 * (int)n;
        if (p <= begin)
            break;
        if (wall->p[p - 1] != 1 || u32(wall, p + 4))
            continue;
        WallType *t = lookup(c, u32(wall, p));
        if (t && t->count == n + 1)
            return t;
    }
    for (int p = begin + 8; p + 9 <= end; p++) {
        if (wall->p[p] != 1 || u32(wall, p - 8) || u32(wall, p - 4) || u32(wall, p + 5))
            continue;
        WallType *t = lookup(c, u32(wall, p + 1));
        if (t)
            return t;
    }
    return NULL;
}
static double layer_width(const WallType *t, int i) {
    int pos = t->data + i * t->stride;
    return round((real_at(t->record, pos + t->stride) - real_at(t->record, pos)) * 1e6) / 1e6;
}
static bool same_definition(const WallType *a, const WallType *b) {
    if (!SAME(a->name, b->name) || fabs(a->width - b->width) > 1e-5 || !!a->stride != !!b->stride)
        return false;
    if (!a->stride)
        return true;
    if (a->count != b->count)
        return false;
    for (int k = 0; k < (int)a->count - 1; k++)
        if (layer_width(a, k) != layer_width(b, k))
            return false;
    return true;
}
static Json *chief_layer(Json *layers, const char *name, double width, const char *material, const char *role) {
    Json *l = push(layers, node(OBJECT));
    setstr(l, "name", name);
    setstr(l, "role", role);
    setstr(l, "material", material);
    setnum(l, "thickness", width);
    return l;
}
static void define_type(Chief *c, WallType *t) {
    if (!t || t->type || SAME(t->kind, "divider"))
        return;
    static const Match baseTypes[] = {{"brick", "brick-10"},
                                      {"stone", "stone-8"},
                                      {"stucco", "stucco-6"},
                                      {"siding|icf|sip|exterior|garage", "siding-6"},
                                      {NULL, NULL}};
    bool six = t->width >= 5.75;
    for (const char *s = t->name; *s; s++)
        if (*s == '6' && !isalnum((unsigned char)s[1]) && s[1] != '_')
            six = true;
    const char *base = SAME(t->kind, "foundation")
                           ? "foundation-8"
                           : classify(t->name, baseTypes, six ? "interior-6" : "interior-4");
    Json *types = get(c->p, "wallTypes"), *example = find_id(types, base), *src = get(example, "layers");
    int n = t->stride ? (int)t->count - 1 : 0;
    if (t->width < .5)
        t->width = type_width(example);
    bool standard = fabs(t->width - type_width(example)) < 1e-6 && (!n || n == count(src));
    for (int i = 0; i < n && standard; i++)
        standard = fabs(layer_width(t, i) - num(at(src, i), "thickness")) < 1e-6;
    if (standard) {
        t->type = base;
        t->width = type_width(example);
        return;
    }
    for (int k = 0; k < c->report->custom_types; k++) {
        WallType *other = c->custom[k];
        if (same_definition(t, other)) {
            t->type = other->type;
            t->width = other->width;
            return;
        }
    }
    c->custom[c->report->custom_types++] = t;
    char buf[48];
    Json *type = push(types, node(OBJECT)), *layers = put(type, "layers", node(ARRAY));
    snprintf(buf, sizeof buf, "chief-wt-%d", c->report->custom_types);
    setstr(type, "id", buf);
    t->type = id(type);
    setstr(type, "name", t->name);
    setstr(type, "use", text(example, "use"));
    int main = 0, wrap = -1;
    if (n == count(src) + 1)
        EACH (src, i)
            if (is(at(src, i), "material", "osb") && layer_width(t, i) <= .1) {
                wrap = i;
                break;
            }
    if (n && n == count(src) + (wrap >= 0)) {
        for (int i = 0; i < n; i++) {
            double width = layer_width(t, i);
            if (i == wrap) {
                chief_layer(layers, "Housewrap", width, "default", "standard");
                continue;
            }
            int index = i - (wrap >= 0 && i > wrap);
            Json *l = push(layers, copy(at(src, index)));
            if (index == (int)num(example, "main")) {
                main = i;
                if (is(l, "role", "framing") && width != num(l, "thickness")) {
                    setstr(l, "name", "Framing");
                    setstr(l, "stud", width >= 7 ? "2x8" : width >= 5 ? "2x6" : "2x4");
                }
            }
            setnum(l, "thickness", width);
        }
    } else if (n) {
        double widest = 0;
        for (int i = 0; i < n; i++) {
            double width = layer_width(t, i);
            snprintf(buf, sizeof buf, "Layer %d", i + 1);
            chief_layer(layers, buf, width, "default", "standard");
            if (width > widest) {
                widest = width;
                main = i;
            }
        }
    } else {
        bool exterior = is(example, "use", "exterior"), foundation = is(example, "use", "foundation");
        const char *mat = text(at(src, 0), "material");
        if (foundation || t->width < 2)
            chief_layer(layers, foundation ? "Concrete" : t->name, t->width, mat, "standard");
        else {
            chief_layer(layers, exterior ? "Exterior Finish" : "Drywall", .5, mat,
                        exterior ? "cladding" : "standard");
            Json *core = chief_layer(layers, "Framing", t->width - 1, "lumber-spf", "framing");
            setstr(core, "stud", t->width >= 6 ? "2x6" : "2x4");
            setnum(core, "spacing", 16);
            setbool(core, "insulation", exterior);
            chief_layer(layers, "Drywall", .5, "drywall", "standard");
            main = 1;
        }
    }
    setnum(type, "main", main);
    t->width = type_width(type);
}
static void chief_defaults(Chief *c) {
    Json *types = get(c->p, "wallTypes"), *s = settings(c->p);
    for (int j = 0; j < 2; j++) {
        Json *best = NULL;
        double uses = 0;
        EACH (types, i) {
            Json *t = at(types, i);
            if (!is(t, "use", j ? "interior" : "exterior") || num(c->uses, id(t)) <= uses)
                continue;
            uses = num(c->uses, id(t));
            best = t;
        }
        if (best) {
            setstr(s, j ? "interiorWallType" : "exteriorWallType", id(best));
            setnum(s, j ? "interiorWallThickness" : "exteriorWallThickness", type_width(best));
        }
    }
}
static bool segment(Record *r, int pos, V *start, V *dir, double *len) {
    *start = pair_at(r, pos);
    *dir = pair_at(r, pos + 16);
    *len = real_at(r, pos + 32);
    return within(*start, 1e7) && fabs(length(*dir) - 1) < 1e-6 && between(*len, 0, 1e5);
}
static double wall_width(Wall *w) {
    return w->type ? w->type->width : 4.5;
}
static void join_walls(Chief *c, Storey *floor0) {
    for (int i = floor0->begin; i < floor0->end; i++) {
        Wall *w = c->walls + i;
        for (int k = 0; k < 2; k++) {
            V p = k ? w->b : w->a, *match = NULL;
            double best = INFINITY;
            for (int j = floor0->begin; j < floor0->end; j++) {
                Wall *other = c->walls + j;
                if (i == j)
                    continue;
                V delta = sub(p, other->a);
                if (fabs(cross(delta, other->dir)) > .001)
                    continue;
                double s = dot(delta, other->dir), len = dist(other->a, other->b);
                double gap = fmax(-s, s - len);
                if (gap < .001) {
                    match = NULL;
                    break;
                }
                if (gap >= best || gap > fmax(wall_width(w), wall_width(other)) * .5 + .001 ||
                    fabs(dot(w->dir, other->dir)) > .9999)
                    continue;
                match = s < 0 ? &other->a : &other->b;
                best = gap;
            }
            if (match)
                *match = p;
        }
    }
}
static bool build_walls(Chief *c, Storey *floor0) {
    Json *walls = get(c->p, "walls");
    floor0->start_wall = count(walls);
    for (int i = floor0->begin; i < floor0->end; i++)
        define_type(c, c->walls[i].type);
    join_walls(c, floor0);
    for (int i = floor0->begin; i < floor0->end; i++) {
        Wall *w = c->walls + i;
        WallType *t = w->type;
        const char *type = t ? t->type : "interior-4";
        Json *options = node(OBJECT);
        if (!t)
            c->report->unknown_types++;
        if (type) {
            setstr(options, "typeId", type);
            setnum(c->uses, type, num(c->uses, type) + 1);
        }
        if (wall_insert(c->p, id(floor0->level), sub(w->a, c->shift), sub(w->b, c->shift), wall_width(w),
                        t ? t->kind : "wall", options, false))
            c->report->walls++;
        else
            skipped(c, 6);
        drop(options);
        if (count(walls) > 8192)
            return false;
    }
    floor0->end_wall = count(walls);
    return true;
}
static const char *door_style(const char *s, double width) {
    if (matches(s, "~doorway~|~cased opening~|pass?through|~passthrough~"))
        return "cased-opening";
    if (contains(s, "garage") ||
        (width >= 96 && !matches(s, "sliding|slider|patio|glass|french|bifold|bi-fold")))
        return width >= 144 ? "door-garage-16" : "door-garage-9";
    if (contains(s, "pocket"))
        return "door-pocket";
    if (matches(s, "bifold|bi-fold"))
        return width >= 48 ? "door-bifold-4" : "door-bifold-2";
    if (contains(s, "barn"))
        return "door-barn";
    if (contains(s, "shower"))
        return "door-shower";
    if (contains(s, "french"))
        return "door-double";
    if (matches(s, "sliding|slider|patio"))
        return width >= 96 ? "door-sliding-3" : "door-sliding-2";
    if (contains(s, "bypass"))
        return "door-bypass";
    if (contains(s, "glass"))
        return width >= 54 ? "door-double" : "door-full-lite";
    return width >= 54 ? "door-double-panel" : "hinged";
}
static const char *window_style(const char *s, Record *r) {
    int n = 1;
    if (r->type == 55) {
        n = 0;
        CHILDREN (r, part)
            if (part->type == 10 || part->type == 55)
                n++;
        if (n < 2)
            n = 2;
    }
    if (contains(s, "bay"))
        return "window-bay";
    if (contains(s, "bow"))
        return "window-bow";
    if (contains(s, "awning"))
        return "window-awning";
    if (contains(s, "hopper"))
        return "window-hopper";
    if (matches(s, "sliding|slider|glider"))
        return n >= 3 ? "window-sliding-3" : "window-sliding-2";
    if (matches(s, "fixed|picture"))
        return "window-fixed";
    if (n >= 3)
        return "window-casement-triple";
    if (n == 2)
        return "window-casement-double";
    return contains(s, "casement") ? "window-casement" : "double-hung";
}
static bool opening(Chief *c, Storey *l, Wall *src, Record *r) {
    for (int attempt = 0; attempt < 2; attempt++) {
        int dh = (c->report->version >= 3500) != (attempt != 0) ? 26 : 20;
        PARTS (r, s) {
            for (int p = s.lo; p <= s.lo + 800 && p + dh + 16 <= s.hi; p++) {
                double pos = real_at(r, p), width = real_at(r, p + 8);
                if (!between(pos, .25, src->len - .25) || !between(width, 6, 360) || !fraction(width, 16, .02))
                    continue;
                double height = real_at(r, p + dh), top = real_at(r, p + dh + 8);
                if (!between(height, 6, 200) || !between(top, height - 2, 260) || !fraction(height, 16, .02) ||
                    !fraction(top, 16, .02))
                    continue;
                V center = sub(add(src->start, mul(src->dir, pos)), c->shift);
                Json *wall = NULL;
                double nearest = INFINITY;
                bool reversed = false;
                for (int k = l->start_wall; k < l->end_wall; k++) {
                    Json *candidate = at(get(c->p, "walls"), k);
                    if (is(candidate, "kind", "divider"))
                        continue;
                    V a = pt(candidate, "a"), b = pt(candidate, "b");
                    double alignment = dot(src->dir, unit(sub(b, a)));
                    if (fabs(alignment) < .9999)
                        continue;
                    double error = dist(center, closest(center, a, b));
                    if (error <= .01 && error < nearest) {
                        nearest = error;
                        wall = candidate;
                        reversed = alignment < 0;
                    }
                }
                if (!wall)
                    return false;
                char title[2048];
                labels(r, 8, title);
                bool door = r->type == 9;
                const char *style = door ? door_style(title, width) : window_style(title, r);
                const char *kind = !door ? "window" : SAME(style, "cased-opening") ? "opening" : "door";
                double lo, hi, off = dist(center, pt(wall, "a")), h = num(wall, "height");
                opening_span(c->p, wall, off, &lo, &hi);
                double sill = door && top - height < 3 ? 0 : fmax(0, top - height);
                double actual_width = fmin(width, hi - lo);
                double actual_offset = clamp(off, lo + actual_width / 2, hi - actual_width / 2);
                double actual_sill = fmin(sill, h - 1);
                double actual_height = fmin(height, h - actual_sill);
                if (fabs(actual_width - width) + fabs(actual_height - height) + fabs(actual_offset - off) +
                        fabs(actual_sill - sill) >
                    .001)
                    c->report->fitted++;
                Json *o = create(c->p, "openings", NULL);
                setstr(o, "wallId", id(wall));
                setstr(o, "style", style);
                setstr(o, "kind", kind);
                setnum(o, "height", actual_height);
                setnum(o, "width", actual_width);
                setnum(o, "offset", actual_offset);
                setnum(o, "sill", actual_sill);
                if (SAME(kind, "door") && c->report->version == 2994 && p == 237 && s.hi >= 660 &&
                    r->p[632] <= 1 && r->p[634] <= 1 && u32(r, 636) == 0x7ffe7ffe) {
                    setbool(o, "hingeAtB", (r->p[632] == 1) != reversed);
                    setbool(o, "swingRight", (r->p[634] == 0) != reversed);
                    double angle = real_at(r, 644), pct = real_at(r, 652);
                    if (between(angle, 0, 180))
                        setnum(o, "openAngle", angle);
                    if (between(pct, 0, 100))
                        setnum(o, "openPct", pct);
                }
                return true;
            }
        }
    }
    return false;
}
static const char *chief_cabinet(const char *s, double w, double d, double h, double z) {
    if (z >= 36) {
        if (contains(s, "microwave"))
            return "cab-wall-microwave";
        if (contains(s, "corner"))
            return "cab-wall-corner";
        if (contains(s, "glass"))
            return "cab-wall-glass";
        return matches(s, "open|shelf") ? "cab-wall-open" : "cab-wall";
    }
    if (h >= 60) {
        if (contains(s, "oven"))
            return "cab-oven";
        if (matches(s, "fridge|refrigerator"))
            return "cab-fridge";
        return contains(s, "linen") ? "cab-linen" : "cab-pantry";
    }
    if (matches(s, "vanity|bathroom sink|oval sink|bathroom fixture"))
        return w >= 54 ? "cab-vanity-double" : "cab-vanity";
    if (contains(s, "island") || (d >= 30 && w >= 48))
        return "cab-island";
    if (contains(s, "sink"))
        return "cab-sink-base";
    if (contains(s, "corner"))
        return "cab-corner-base";
    if (contains(s, "drawer"))
        return "cab-drawer-base";
    return contains(s, "filler") ? "cab-filler-base" : "cab-base";
}

static const Match fixture_types[] = {
    {"floor register", "mep-floor-register"},
    {"tub?shower", "fx-tub-alcove-60x30"},
    {"fireplace|mantel|hearth", "fx-fireplace-zero-clearance"},
    {"wood stove", "fx-wood-stove"},
    {"refrigerator|fridge", "fx-fridge-french-36"},
    {"wine|beverage", "fx-wine-cooler-24"},
    {"dishwasher", "fx-dishwasher-24"},
    {"microwave", "fx-microwave-otr-30"},
    {"range hood|vent hood|hood", "fx-hood-wall-36"},
    {"cooktop", "fx-cooktop-gas-36"},
    {"wall oven|double oven", "fx-wall-oven-double-30"},
    {"range|stove|oven", "fx-range-gas-36"},
    {"washer*dryer|stacked", "fx-washer-dryer-stacked-27"},
    {"washer|washing", "fx-washer-front-27"},
    {"dryer", "fx-dryer-front-27"},
    {"laundry sink|utility sink", "fx-laundry-sink-25"},
    {"farmhouse|apron*sink", "fx-sink-farmhouse-33"},
    {"pedestal*sink", "fx-sink-pedestal"},
    {"toilet|water closet|~wc~", "fx-toilet-elongated"},
    {"bidet", "fx-bidet"},
    {"bathtub|garden tub|slipper|clawfoot|freestanding*tub|soaking|~tub~", "fx-tub-freestanding-66"},
    {"shower", "fx-shower-walk-in-60x36"},
    {"sink|lavatory", "fx-sink-undermount-bath"},
    {"sectional", "furn-sectional"},
    {"loveseat", "furn-loveseat"},
    {"sofa|couch", "furn-sofa"},
    {"recliner", "furn-recliner"},
    {"office chair|desk chair|swivel", "furn-office-chair"},
    {"bar stool|counter stool|stool", "furn-counter-stool"},
    {"armchair|chair", "furn-armchair"},
    {"ottoman", "furn-ottoman"},
    {"king*bed|queen*bed|~bed~|mattress", "furn-bed-queen"},
    {"l-desk|l shaped desk|corner desk", "furn-l-desk"},
    {"desk", "furn-desk"},
    {"coffee table", "furn-coffee-table"},
    {"end table|side table|nightstand", "furn-end-table"},
    {"dining*table|table", "furn-console-table"},
    {"bookcase|bookshelf", "furn-bookcase"},
    {"filing|file cabinet", "furn-filing-cabinet"},
    {"shelf|shelving|closet rod|rack", "furn-shelving-unit"},
    {"workbench", "furn-workbench"},
    {"~tv~|television|monitor", "furn-tv-65"},
    {"media|credenza|buffet|console", "furn-media-console"},
    {"piano", "furn-piano"},
    {"mirror", "furn-wall-mirror"},
    {"rug|carpet", "furn-rug-5x8"},
    {"grill|bbq", "furn-grill"},
    {"hot tub|spa", "furn-hot-tub"},
    {"plant|tree|ficus", "furn-plant-ficus"},
    {NULL, NULL}};
static const Match electrical_types[] = {{"ceiling fan", "el-fan-light"},
                                         {"bath*fan|exhaust", "el-bath-fan"},
                                         {"fan", "el-fan-light"},
                                         {"recessed|can light|down light", "el-light-recessed-6"},
                                         {"chandelier", "el-light-chandelier"},
                                         {"pendant", "el-light-pendant"},
                                         {"sconce", "el-light-sconce"},
                                         {"vanity", "el-light-vanity"},
                                         {"track", "el-light-track"},
                                         {"flood|exterior", "el-light-flood"},
                                         {"smoke", "el-smoke"},
                                         {"thermostat", "el-thermostat"},
                                         {"gfci|gfi", "el-outlet-gfci"},
                                         {"220v|range|dryer", "el-outlet-dryer"},
                                         {"duplex|outlet|receptacle", "el-outlet-duplex"},
                                         {"dimmer", "el-switch-dimmer"},
                                         {"3-way|3 way|three way", "el-switch-3way"},
                                         {"switch", "el-switch"},
                                         {NULL, NULL}};
static const Match import_room_types[] = {{"kitchen", "kitchen"},
                                          {"pantry", "pantry"},
                                          {"dining", "dining"},
                                          {"nook|breakfast", "nook"},
                                          {"master|primary|bedroom|~bed~|~br~", "bedroom"},
                                          {"bath|powder|toilet|~wc~|shower", "bath"},
                                          {"closet|wardrobe|wic", "closet"},
                                          {"laundry|utility", "laundry"},
                                          {"mud room|mudroom", "mud-room"},
                                          {"garage|carport", "garage"},
                                          {"study", "study"},
                                          {"office", "office"},
                                          {"family", "family"},
                                          {"great", "great-room"},
                                          {"living", "living"},
                                          {"foyer|entry|vestibule", "entry"},
                                          {"hall|corridor", "hall"},
                                          {"porch", "porch"},
                                          {"patio", "patio"},
                                          {"deck", "deck"},
                                          {"basement|cellar", "basement"},
                                          {"attic", "attic"},
                                          {"bonus", "bonus"},
                                          {"media|theater", "media"},
                                          {"gym|exercise", "gym"},
                                          {"den", "den"},
                                          {"storage|mech", "storage"},
                                          {NULL, NULL}};

static bool box_item(Chief *c, Storey *floor0, Record *r) {
    PARTS (r, s) {
        for (int p = s.lo; p + 60 <= s.hi; p++) {
            V pos = pair_at(r, p), dir = pair_at(r, p + 16);
            double d = real_at(r, p + 32);
            if (!between(d, .5, 400) || !within(pos, 50000) || !(fabs(length(dir) - 1) < .0001))
                continue;
            for (int legacy = 0; legacy < 2; legacy++) {
                int hpos = p + (legacy ? 44 : 48);
                if (hpos + 16 > s.hi)
                    continue;
                double w = legacy ? u32(r, p + 40) / 16. : real_at(r, p + 40);
                double h = real_at(r, hpos), top = real_at(r, hpos + 8);
                if (!between(w, .5, 500) || !between(h, .5, 300) || !between(top, h - 2, 400))
                    continue;
                double z = fmax(0, top - h);
                char all[2048];
                const char *name = labels(r, 8, all);
                const char *catalog =
                    r->type == 15 ? chief_cabinet(all, w, d, h, z) : classify(all, fixture_types, "shape-box");
                if (!get(get(app.lib.data, "items"), catalog))
                    catalog = "shape-box";
                Json *item = create(c->p, "objects", id(floor0->level));
                setstr(item, "catalogId", catalog);
                if (name && r->type == 123)
                    setstr(item, "label", name);
                setxy(item, sub(add(pos, mul(dir, d / 2)), c->shift));
                setnum(item, "rotation", atan2(-dir.x, dir.y));
                setnum(item, "width", w);
                setnum(item, "depth", d);
                setnum(item, "height", h);
                setnum(item, "elevation", z);
                return true;
            }
        }
    }
    return false;
}
static bool device_position(V a) {
    return within(a, 50000) && (a.x == 0 || fabs(a.x) >= 1e-6) && (a.y == 0 || fabs(a.y) >= 1e-6) &&
           (a.x || a.y);
}
static bool electrical(Chief *c, Storey *floor0, Record *r) {
    char all[2048];
    labels(r, 8, all);
    if (!*all || matches(all, "Construction Notes|Electrical Notes|Floor Plan Notes"))
        return false;
    V pos = {0};
    PARTS (r, s) {
        if (c->report->version == 2994 && s.lo <= 223 && s.hi >= 239 && device_position(pair_at(r, 223))) {
            pos = pair_at(r, 223);
            break;
        }
        for (int i = s.lo + 140; i <= s.lo + 320 && i + 16 <= s.hi; i++) {
            V q = pair_at(r, i);
            if (!device_position(q) || (fabs(q.x) < 1 && fabs(q.y) < 1) || !fraction(q.x, 16, .02) ||
                !fraction(q.y, 16, .02))
                continue;
            if (q.x && q.y) {
                pos = q;
                break;
            }
            if (!device_position(pos))
                pos = q;
        }
        if (device_position(pos))
            break;
    }
    if (!device_position(pos))
        return false;
    const char *catalog = classify(all, electrical_types, "el-light-flush");
    Json *def = get(get(app.lib.data, "items"), catalog), *o = create(c->p, "objects", id(floor0->level));
    setstr(o, "catalogId", catalog);
    setxy(o, sub(pos, c->shift));
    setnum(o, "rotation", 0);
    setnum(o, "width", number(def, "width", 12));
    setnum(o, "depth", number(def, "depth", 12));
    setnum(o, "height", number(def, "height", 6));
    setnum(o, "elevation",
           matches(catalog, "fan|light|smoke") ? fmax(0, floor0->height - num(o, "height")) : 16);
    return true;
}
typedef struct {
    const char *name;
    V center;
    double height;
} RoomInfo;
static RoomInfo room_info(Record *r, bool x12) {
    RoomInfo info = {.center = {NAN, NAN}};
    const char *name = string_at(r, 50, 80);
    if (!name)
        name = string_at(r, 85, 80);
    for (int i = 28; !name && i < 148 && i + 5 < r->len; i++) {
        name = string_at(r, i, 80);
        if (name && boilerplate(name))
            name = NULL;
    }
    int start = name ? (int)((const BYTE *)name - r->p + strlen(name) + 1) : 48;
    if (name && !SAME(name, "Default"))
        info.name = name;
    if (x12 && name && start + 19 <= r->len && r->p[start + 18] <= 1) {
        int at0 = start + 19 + r->p[start + 18] * 16;
        if (at0 + 192 <= r->len) {
            if (real_at(r, at0) < 0 && real_at(r, at0 + 8) < 0)
                return (RoomInfo){0};
            V q = pair_at(r, at0 + 32);
            if (between(real_at(r, at0 + 16), .001, 5000) && between(real_at(r, at0 + 24), .001, 5000) &&
                within(q, 50000)) {
                info.center = q;
                double h = real_at(r, at0 + 184);
                if (between(h, 36, 600))
                    info.height = h;
                return info;
            }
        }
    }
    for (int i = start; i <= start + 120 && i + 32 <= r->len; i++) {
        double w = real_at(r, i), d = real_at(r, i + 8);
        V q = pair_at(r, i + 16);
        if (between(w, 12, 5000) && between(d, 12, 5000) && within(q, 50000) && fraction(w, 16, .05) &&
            fraction(d, 16, .05)) {
            info.center = q;
            break;
        }
    }
    PARTS (r, s)
        for (int i = s.lo + 120; i + 8 <= s.hi; i++) {
            double h = real_at(r, i);
            if (between(h, 84, 180) && fraction(h, 8, .0001) &&
                (fmod(h, 12) < .01 || fabs(fmod(h, 12) - 1.125) < .01)) {
                info.height = h;
                return info;
            }
        }
    return info;
}
static void note(Chief *c, Storey *floor0, V pos, const char *s, double height) {
    int lines = 1;
    for (const char *p = s; *p; p++)
        if (*p == '\n')
            lines++;
    double size = height ? clamp(height / (1.5 * lines), 1, 48) : 8;
    Json *o = create(c->p, "annotations", id(floor0->level));
    setstr(o, "kind", "text");
    setstr(o, "text", s);
    setstr(o, "align", "center");
    setnum(o, "size", size);
    setpt(o, "at", sub(pos, v(0, (height ? height : size * lines) / 2)));
}
static bool rich_text(Chief *c, Storey *floor0, Record *r) {
    V pos = pair_at(r, 50);
    double h = real_at(r, 82);
    if (!within(pos, 1e5) || !between(h, .001, 5000) || !between(real_at(r, 90), .001, 5000))
        return false;
    wchar_t text0[8194];
    int n = 0;
    CHILDREN (r, part) {
        if (part->type != 329 && part->type != 330)
            continue;
        for (int i = 12; i + 8 <= part->len; i++) {
            if (u32(part, i - 4) != 1)
                continue;
            unsigned len = u32(part, i);
            if (len == 0 || len > 4096 || i + 4 + 4 * (int)len > part->len || n + 1 + 2 * len >= COUNT(text0))
                continue;
            int before = n;
            if (n)
                text0[n++] = '\n';
            for (unsigned j = 1; j <= len; j++) {
                unsigned cp = u32(part, i + (int)j * 4);
                if (cp < 32 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) {
                    n = before;
                    break;
                }
                if (cp > 65535) {
                    cp -= 65536;
                    text0[n++] = (wchar_t)(0xd800 + (cp >> 10));
                    cp = 0xdc00 + (cp & 1023);
                }
                text0[n++] = (wchar_t)cp;
            }
            if (n > before)
                i += 4 * (int)len + 3;
        }
    }
    if (!n)
        return false;
    text0[n] = 0;
    char buf[32768];
    if (!WideCharToMultiByte(CP_UTF8, 0, text0, -1, buf, sizeof buf, NULL, NULL))
        return false;
    note(c, floor0, sub(pos, c->shift), buf, h);
    return true;
}
static bool dimension(Chief *c, Storey *floor0, Record *r) {
    unsigned n = u32(r, 442);
    if (n < 2 || n > 1024 || r->len < 446 + 120 * (int)n)
        return false;
    V axis = pair_at(r, 359), start = pair_at(r, 383);
    double len = length(axis);
    if (!between(len, .001, 1e5))
        return false;
    V dir = unit(axis), points[1024];
    double prev = -1;
    for (unsigned i = 0; i < n; i++) {
        int p = 446 + (int)i * 126;
        if (i == n - 1) {
            int adjust[] = {0, 2, 6}, j;
            for (j = 0; j < 3; j++)
                if (fabs(real_at(r, p - adjust[j]) - len) < .001) {
                    p -= adjust[j];
                    break;
                }
            if (j == 3)
                return false;
        }
        double s = real_at(r, p), d = real_at(r, p + 8);
        if (!between(s, -.001, len + .001) || !(s > prev) || !(fabs(d) <= 1e5))
            return false;
        points[i] = sub(add(start, add(mul(dir, s), mul(perp(dir), d))), c->shift);
        if (!within(points[i], 1e7))
            return false;
        prev = s;
    }
    c->vertices += (int)n;
    if (c->vertices > MAX_VERTICES)
        return false;
    Json *o = create(c->p, "dimensions", id(floor0->level));
    setstr(o, "kind", "linear");
    setstr(o, "tool", "manual");
    setnum(o, "dir", atan2(dir.y, dir.x));
    setnum(o, "offset", -real_at(r, 454));
    setpt(o, "a", points[0]);
    setpt(o, "b", points[n - 1]);
    Json *mid = put(o, "mid", node(ARRAY));
    for (unsigned i = 1; i < n - 1; i++)
        push(mid, point(points[i]));
    return true;
}
static unsigned big_word(const BYTE *p) {
    return ((unsigned)p[0] << 8) | p[1];
}
static Json *chief_picture(Chief *c, Record *r, Json *pts) {
    if (r->len < 242 || count(get(c->p, "textures")) >= 256)
        return NULL;
    uint32_t len = u32(r, 226);
    if (len < 12 || len > 8 * 1024 * 1024 - c->image_bytes || len > (unsigned)r->len - 230)
        return NULL;
    const BYTE *jpeg = r->p + 230;
    if (big_word(jpeg) != 0xffd8 || big_word(jpeg + len - 2) != 0xffd9)
        return NULL;
    for (unsigned pos = 2; pos + 9 < len && jpeg[pos] == 0xff;) {
        unsigned marker = jpeg[pos + 1], size = big_word(jpeg + pos + 2);
        if (size < 2 || pos + 2 + size > len)
            return NULL;
        if ((marker == 0xc0 || marker == 0xc2) && size >= 8) {
            unsigned pixels = big_word(jpeg + pos + 5) * big_word(jpeg + pos + 7);
            if (!pixels || pixels > 16000000)
                return NULL;
            Json *picture = node(OBJECT);
            if (!set_picture_bytes(picture, jpeg, len, true)) {
                drop(picture);
                return NULL;
            }
            Json *textures = ensure(c->p, "textures", ARRAY);
            char code[64], label[80];
            snprintf(code, sizeof code, "chief-image-%d", count(textures) + 1);
            snprintf(label, sizeof label, "Imported picture %d", count(textures) + 1);
            setstr(picture, "id", code);
            setstr(picture, "name", label);
            setnum(picture, "width", dist(xy(at(pts, 0)), xy(at(pts, 1))));
            setnum(picture, "height", dist(xy(at(pts, 0)), xy(at(pts, 3))));
            c->image_bytes += len;
            return push(textures, picture);
        }
        pos += 2 + size;
    }
    return NULL;
}
static bool cad(Chief *c, Storey *floor0, Record *r) {
    bool closed = r->type == 52 || r->type == 33 || r->type == 75;
    Json *pts = node(ARRAY);
    if (r->type == 67) {
        V q = pair_at(r, 95);
        if (!within(q, 1e5))
            goto invalid;
        push(pts, point(sub(q, c->shift)));
    } else if (r->type == 33 || r->type == 75) {
        V pos, dir, q[4];
        double h, w = real_at(r, 90);
        if (!segment(r, 50, &pos, &dir, &h) || !within(pos, 1e5) || h <= 0 || !between(w, .001, 1e5))
            goto invalid;
        footprint(sub(pos, c->shift), atan2(-dir.x, dir.y), w, h, q);
        for (int i = 0; i < 4; i++)
            push(pts, point(q[i]));
    } else {
        uint32_t n = r->type == 31 ? 1 : u32(r, 272);
        if (n < 1 || n > 8192 || 276 + 84 * (int)n > r->len)
            goto invalid;
        int start = 276;
        V last = {0};
        Record *style = r->first;
        for (unsigned i = 0; i < n; i++) {
            if (start + 84 > r->len || (r->type != 31 && word_at(r, start) != 31))
                goto invalid;
            int pos = style && style->type == 131 ? offset(r, style) + style->len + 25 : start + 44;
            V p, u;
            double len;
            if (!segment(r, pos, &p, &u, &len) || len <= 0 || (i && dist(p, last) > .01))
                goto invalid;
            push(pts, point(sub(p, c->shift)));
            last = add(p, mul(u, len));
            if (i + 1 < n) {
                if (style)
                    start = pos + 47;
                else {
                    int stride = 135;
                    for (; stride <= 183; stride += 16)
                        if (start + stride + 24 <= r->len && word_at(r, start + stride) == 31 &&
                            r->p[start + stride + 23] == 254)
                            break;
                    if (stride > 183)
                        goto invalid;
                    start += stride;
                }
                if (style)
                    style = style->next;
            }
        }
        if (closed) {
            if (count(pts) < 3 || dist(sub(last, c->shift), xy(at(pts, 0))) > .01)
                goto invalid;
        } else
            push(pts, point(sub(last, c->shift)));
    }
    c->vertices += count(pts);
    if (c->vertices > MAX_VERTICES)
        goto invalid;
    Json *pic = NULL;
    if (r->type == 75 && !(pic = chief_picture(c, r, pts)))
        goto invalid;
    Json *o = create(c->p, "cadShapes", id(floor0->level));
    if (pic) {
        setstr(o, "imageId", id(pic));
        setbool(o, "box", true);
    }
    setstr(o, "kind", count(pts) == 1 ? "point" : count(pts) == 2 ? "line" : "polyline");
    setbool(o, "closed", closed);
    put(o, "pts", pts);
    if (r->type == 48 && r->first)
        setstr(o, "arrowEnd", "arrow");
    return true;
invalid:
    drop(pts);
    return false;
}

/* Inline segments are separate closed rings. A gap invalidates the profile. */
static Json *outlines(Chief *c, Record *r, int end) {
    Json *rings = node(ARRAY), *ring = NULL;
    Record *child = r->first;
    int left = 0;
    V last = {0};
    for (int i = 12; i + 84 <= end; i++) {
        if (word_at(r, i) != 31)
            continue;
        while (child && offset(r, child) + child->len <= i)
            child = child->next;
        if (child && offset(r, child) <= i)
            continue;
        int pos = child && child->type == 131 && offset(r, child) == i + 19
                      ? offset(r, child) + child->len + 25
                      : i + ((r->p[i + 18] == 1 && u32(r, i + 19) == 1) ? 56 : 44);
        V q, d;
        double len;
        if (pos + 40 > end || r->p[pos - 21] != 254 || !segment(r, pos, &q, &d, &len))
            continue;
        if (!left) {
            uint32_t n = u32(r, i - 4);
            if (n < 3 || n > 8192)
                continue;
            left = (int)n;
            ring = push(rings, node(ARRAY));
        } else if (dist(last, q) > .01)
            goto invalid;
        last = add(q, mul(d, len));
        if (++c->vertices > MAX_VERTICES)
            goto invalid;
        if (len > .001)
            push(ring, point(sub(q, c->shift)));
        if (!--left && (count(ring) < 3 || dist(sub(last, c->shift), xy(at(ring, 0))) > .01))
            goto invalid;
        i = pos + 39;
    }
    if (!left && count(rings))
        return rings;
invalid:
    drop(rings);
    return NULL;
}
static bool roof(Chief *c, Storey *floor0, Record *r) {
    bool newer = c->report->version >= 3500;
    int stop = r->len, delta = newer ? 76 : 68;
    CHILDREN (r, part)
        if (part->type == 50 || part->type == 93) {
            stop = offset(r, part);
            break;
        }
    for (int pos = stop - delta - 8; pos >= 33 && pos >= stop - 1024; pos--) {
        if (r->p[pos - 21] != 254 || u32(r, pos - 20) != UINT32_MAX || !between(u32(r, pos + 64), 1, 2))
            continue;
        V a, dir;
        double len, angle = real_at(r, pos + delta);
        if (!segment(r, pos, &a, &dir, &len) || len < .01 || !between(angle, 0, atan(4)))
            continue;
        double pitch = round(tan(angle) * 12e6) / 1e6;
        if (!floor0) {
            c->pitch = pitch;
            return true;
        }
        double h = real_at(r, pos + 56) + (newer ? real_at(r, pos + 68) : 0);
        if (!(fabs(h) <= 1e5))
            return false;
        Json *rings = outlines(c, r, pos - 25), *outer = at(rings, 0);
        double area = 0;
        EACH (outer, i)
            area += cross(xy(at(outer, i)), xy(at(outer, (i + 1) % count(outer))));
        if (fabs(area) <= .02) {
            drop(rings);
            return false;
        }
        if (c->bounds) {
            EACH (outer, i)
                include(c->bounds, xy(at(outer, i)));
            drop(rings);
            return true;
        }
        if (area < 0)
            for (int k = 0; k < count(outer) / 2; k++) {
                int z = count(outer) - k - 1;
                Json *tmp = outer->child[k];
                outer->child[k] = outer->child[z];
                outer->child[z] = tmp;
            }
        Json *o = create(c->p, "roofPlanes", id(floor0->level)), *s = settings(c->p);
        put(o, "outline", copy(outer));
        remove_at(rings, 0);
        if (count(rings))
            put(o, "cutouts", rings);
        else
            drop(rings);
        a = sub(a, c->shift);
        setpt(o, "baseA", a);
        setpt(o, "baseB", add(a, mul(dir, len)));
        setpt(o, "up", perp(dir));
        if (isfinite(floor0->z))
            h += num(floor0->level, "elevation") - floor0->z;
        setnum(o, "baseHeight", h);
        setnum(o, "pitch", pitch);
        setnum(o, "thickness", number(s, "roofThickness", 8) * hypot(1, pitch / 12));
        setnum(o, "rafterDepth", number(s, "rafterDepth", 7.25));
        setstr(o, "framing", "rafters");
        setbool(o, "auto", false);
        setstr(o, "material", text(s, pitch < 2 ? "lowSlopeMaterial" : "roofMaterial"));
        return true;
    }
    return false;
}
static Json *stair(Chief *c, Storey *floor0, V pos, V dir, double width, double rise, bool landing) {
    Json *o = create(c->p, "stairs", id(floor0->level));
    setstr(o, "type", landing ? "landing" : "straight");
    setnum(o, "tread", 0);
    setnum(o, "nosing", landing ? 0 : 1);
    setbool(o, "railLeft", !landing);
    setbool(o, "railRight", !landing);
    setstr(o, "railStyle", "balusters");
    setnum(o, "railHeight", 36);
    setstr(o, "stringers", "closed");
    setxy(o, pos);
    setnum(o, "rotation", atan2(dir.x, -dir.y));
    setnum(o, "width", width);
    setnum(o, "rise", rise);
    return o;
}
static bool landing(Chief *c, Storey *floor0, Record *r) {
    double h = real_at(r, r->len - 26);
    if (!between(h, 1, 600))
        return false;
    Json *rings = outlines(c, r, offset(r, child_of(r, 93))), *q = at(rings, 0);
    if (count(q) != 4) {
        drop(rings);
        return false;
    }
    V a = xy(at(q, 0)), b = xy(at(q, 1)), d = xy(at(q, 2)), e = xy(at(q, 3));
    drop(rings);
    double w = dist(a, b), len = dist(a, e);
    if (!between(w, 12, 240) || !between(len, 12, 1200) || fabs(w - dist(d, e)) > .01 ||
        fabs(len - dist(b, d)) > .01 || fabs(dist(a, d) - dist(b, e)) > .01)
        return false;
    if (c->bounds) {
        include(c->bounds, mul(add(a, d), .5));
        return true;
    }
    Json *o = stair(c, floor0, mul(add(a, d), .5), unit(sub(e, a)), w, h, true);
    setnum(o, "length", len);
    return true;
}
static bool flight(Chief *c, Storey *floor0, Record *r) {
    int steps = 0;
    V a = {0}, dir = {0};
    double run = 0;
    PARTS (r, s) {
        if (s.lo > 65536)
            break;
        for (int i = s.lo + 25; i + 47 <= s.hi && i + 47 <= 65536; i++) {
            if (r->p[i - 21] != 254 || r->p[i + 40] != 1 || u32(r, i + 41) != 4)
                continue;
            int n = (int)word_at(r, i + 45);
            V p, u;
            double len;
            if (n < 1 || n > 79 || !segment(r, i, &p, &u, &len) || !between(len, 4 * n, 30 * n))
                continue;
            if (!steps) {
                a = p;
                dir = u;
            } else if (dist(p, add(a, mul(dir, run))) > .01 || dist(u, dir) > 1e-5)
                return false;
            steps += n;
            run += len;
            i += 46;
        }
    }
    if (!steps || steps > 79)
        return false;
    PARTS (r, s) {
        if (s.lo < 100)
            continue;
        for (int p = s.lo + 4; p <= s.lo + 17; p += 13)
            for (int delta = 149; delta <= 150; delta++) {
                int at0 = p + delta;
                if (at0 + 26 > s.hi || word_at(r, at0) != (unsigned)steps)
                    continue;
                double w = real_at(r, p), top = real_at(r, p + 8), bottom = real_at(r, p + 16),
                       riser = real_at(r, at0 + 2);
                if (!between(w, 12, 240) || !between(riser, 1, 20) || (steps + 1) * riser > 600 ||
                    !(fabs(bottom) <= 1e5) || !(fabs(run - real_at(r, at0 - 8) * steps) < .01) ||
                    !(fabs(top - bottom - steps * riser) < .01))
                    continue;
                if (c->bounds) {
                    include(c->bounds, a);
                    return true;
                }
                Json *o = stair(c, floor0, sub(a, c->shift), dir, w, riser * (steps + 1), false);
                setnum(o, "risers", steps + 1);
                setnum(o, "tread", run / steps);
                if (isfinite(floor0->z))
                    bottom += num(floor0->level, "elevation") - floor0->z;
                setnum(o, "bottom", bottom);
                return true;
            }
    }
    return false;
}
static bool collect_floors(Chief *c, Record *file) {
    bool x12 = c->report->version == 2994;
    Bounds limits = {0};
    c->bounds = &limits;
    CHILDREN (file, fl) {
        if (fl->type == 50 && !isfinite(c->pitch))
            roof(c, NULL, fl);
        if (fl->type != 30)
            continue;
        Storey floor0 = {.record = fl, .begin = c->nwalls, .z = NAN};
        int header = x12 ? 295 : c->report->version == 3589 ? 477 : 0;
        if (header && offset(fl, fl->first) >= header + 17) {
            double z = real_at(fl, header), h = real_at(fl, header + 9);
            if (fabs(z) <= 1e5)
                floor0.z = z;
            if (between(h, 36, 600))
                floor0.height = h;
        }
        bool populated = false;
        int heights[4801] = {0}, best = 0;
        CHILDREN (fl, r) {
            if (++c->items > MAX_ITEMS)
                return false;
            if (r->type == 6) {
                Record *line = child_of(r, 31);
                Wall w = {.record = r};
                if (!line || !segment(line, 50, &w.start, &w.dir, &w.len) || w.len < 1) {
                    skipped(c, r->type);
                    continue;
                }
                if (c->nwalls >= MAX_WALLS)
                    return false;
                w.a = w.start;
                w.b = add(w.start, mul(w.dir, w.len));
                w.type = wall_type(c, r, line);
                include(&limits, w.a);
                include(&limits, w.b);
                c->walls[c->nwalls++] = w;
                populated = true;
            } else if (r->type == 23) {
                int h = (int)round(8 * room_info(r, x12).height);
                if (h > 0 && h < COUNT(heights) && ++heights[h] > heights[best])
                    best = h;
            } else if (r->type == 46 || r->type == 47 || r->type == 50) {
                bool ok = r->type == 46   ? flight(c, &floor0, r)
                          : r->type == 47 ? landing(c, &floor0, r)
                                          : roof(c, &floor0, r);
                if (c->vertices > MAX_VERTICES)
                    return false;
                if (ok)
                    populated = true;
                else {
                    skipped(c, r->type);
                    r->type = -1;
                }
            } else if (r->type == 15 || r->type == 123 || r->type == 21 || r->type == 25 ||
                       (x12 && (r->type == 24 || r->type == 31 || r->type == 33 || r->type == 48 ||
                                r->type == 52 || r->type == 67 || r->type == 75 || r->type == 320)))
                populated = true;
        }
        if (!populated)
            continue;
        if (c->nfloors >= COUNT(c->floors))
            return false;
        floor0.end = c->nwalls;
        if (!floor0.height)
            floor0.height = best ? best / 8. : 108;
        c->floors[c->nfloors++] = floor0;
    }
    c->bounds = NULL;
    c->vertices = 0;
    if (!c->nfloors) {
        c->report->error = c->report->skipped
                               ? L"No supported drawing objects were found in this .plan file."
                               : L"No readable floors found. Choose a Chief Architect .plan file.";
        return false;
    }
    if (limits.valid && !within(mul(add(limits.lo, limits.hi), .5), 12000))
        c->shift = v(floor(limits.lo.x / 12 + .5) * 12, floor(limits.lo.y / 12 + .5) * 12);
    c->report->shifted = length(c->shift) > 0;
    return true;
}
static void levels(Chief *c) {
    Storey *first = c->floors;
    int foundations = 0;
    for (int i = first->begin; i < first->end; i++)
        if (c->walls[i].type && SAME(c->walls[i].type->kind, "foundation"))
            foundations++;
    bool basement =
        c->nfloors >= 2 && ((first->z < 0 && first[1].z == 0) || foundations * 2 > first->end - first->begin);
    for (int i = 0; i < c->nfloors; i++) {
        Storey *l = c->floors + i;
        Json *o = l->level = create(c->p, "levels", NULL);
        char name[48];
        snprintf(name, sizeof name, "L%d", i + 1);
        setstr(o, "id", name);
        snprintf(name, sizeof name, "Floor %d", i + 1 - (int)basement);
        setstr(o, "name", basement && !i ? "Basement" : name);
        setstr(o, "kind", basement && !i ? "basement" : "floor");
        double gap = i ? l->z - l[-1].z - l[-1].height : 12;
        if (!between(gap, .001, 100))
            gap = 12;
        setnum(o, "floorThickness", gap);
        setnum(o, "height", l->height);
        setnum(o, "elevation", i ? num(l[-1].level, "elevation") + l[-1].height + gap : 0);
    }
    if (basement) {
        double offset0 = num(first[1].level, "elevation");
        for (int i = 0; i < c->nfloors; i++)
            setnum(first[i].level, "elevation", num(first[i].level, "elevation") - offset0);
    }
    setnum(settings(c->p), "ceilingHeight", first[basement ? 1 : 0].height);
}

static int stair_mark(const char *s) {
    char label[6] = {0};
    int n = 0;
    while (*s) {
        if (!strncmp(s, "\xe2\x86\x91", 3) || !strncmp(s, "\xe2\x86\x93", 3)) {
            s += 3;
            continue;
        }
        if (!isspace((unsigned char)*s) && !strchr("/\\<>^", *s)) {
            if (n >= 4)
                return 0;
            label[n++] = (char)toupper((unsigned char)*s);
        }
        s++;
    }
    return SAME(label, "UP") ? 1 : SAME(label, "DN") || SAME(label, "DOWN") ? -1 : 0;
}
static const char *room_name_type(const char *name) {
    Json *rooms = get(app.lib.data, "rooms");
    EACH (rooms, i) {
        Json *room = at(rooms, i);
        if (!_stricmp(id(room), name) || !_stricmp(text(room, "label"), name))
            return id(room);
    }
    return classify(name, import_room_types, NULL);
}
static void room_labels(Chief *c, Storey *l, Faces *faces) {
    // A named room takes precedence over a text label occupying the same space.
    for (int priority = 2; priority >= 0; priority--)
        CHILDREN (l->record, r) {
            const char *name;
            V pos;
            bool plain = false;
            if (priority == 2 && r->type == 23) {
                RoomInfo info = room_info(r, c->report->version == 2994);
                name = info.name;
                pos = info.center;
            } else if (priority < 2 && r->type == 25) {
                char strings[2048];
                name = labels(r, 72, strings);
                pos = pair_at(r, 50);
                int32_t layer = (int32_t)u32(r, 42);
                plain = layer != 0 && layer != -3;
            } else
                continue;
            if (!name || !within(pos, 50000))
                continue;
            const char *type = room_name_type(name);
            if (priority < 2 && priority != (type != NULL))
                continue;
            pos = sub(pos, c->shift);
            int index = room_at(faces, pos);
            Json *existing = index >= 0 ? faces->room[index].tag : NULL;
            if (!plain && existing && is(existing, "name", name)) {
                if (priority < 2)
                    setpt(existing, "at", pos);
            } else if (plain || index < 0 || existing || (!priority && strlen(name) > 22) || stair_mark(name)) {
                note(c, l, pos, name, 0);
            } else {
                Json *tag = faces->room[index].tag = create(c->p, "roomTags", id(l->level));
                setstr(tag, "name", name);
                c->report->rooms++;
                setpt(tag, "at", pos);
                if (type)
                    setstr(tag, "type", type);
                if (type && SAME(type, "unspecified"))
                    setstr(ensure(tag, "typeApplied", OBJECT), "type", type);
            }
        }
}
static bool base_molding(Chief *c, Record *r) {
    Record *profile = child_of(r, 122);
    const char *name = profile ? string_at(profile, 12, 120) : NULL;
    double width = real_at(r, 40), height = real_at(r, 48);
    if (!name || !SAME(name, "Default Base Molding") || !(width > 0 && width < 12 && height > 0 && height < 48))
        return false;
    Json *m = get(settings(c->p), "moldings");
    if (get(m, "baseWidth")) {
        if (num(m, "baseWidth") != width || num(m, "baseHeight") != height)
            c->report->molding_varies = true;
        return true;
    }
    setstr(m, "baseProfile", "base-flat");
    setnum(m, "baseWidth", width);
    setnum(m, "baseHeight", height);
    setstr(m, "chairRailIn", "none");
    setstr(m, "crownIn", "none");
    return true;
}
static bool furnishings(Chief *c, Storey *l) {
    for (int i = l->begin; i < l->end; i++) {
        Wall *w = c->walls + i;
        CHILDREN (w->record, r) {
            if (r->type != 9 && r->type != 10 && r->type != 55)
                continue;
            if (++c->items > MAX_ITEMS)
                return false;
            if (!opening(c, l, w, r))
                skipped(c, r->type);
        }
    }
    bool x12 = c->report->version == 2994;
    CHILDREN (l->record, r) {
        bool ok;
        switch (r->type) {
        case -1:
        case 6:
        case 23:
        case 25:
            continue;
        case 15:
        case 123:
            ok = box_item(c, l, r);
            break;
        case 21:
            ok = electrical(c, l, r);
            break;
        case 46:
            ok = flight(c, l, r);
            break;
        case 47:
            ok = landing(c, l, r);
            break;
        case 50:
            ok = roof(c, l, r);
            break;
        case 24:
            ok = x12 && dimension(c, l, r);
            break;
        case 31:
        case 33:
        case 48:
        case 52:
        case 67:
        case 75:
            ok = x12 && cad(c, l, r);
            break;
        case 93:
            ok = x12 && base_molding(c, r);
            break;
        case 320:
            ok = x12 && rich_text(c, l, r);
            break;
        default:
            ok = false;
            break;
        }
        if (!ok)
            skipped(c, r->type);
        else if (r->type == 15)
            c->report->cabinets++;
        else if (r->type == 123)
            c->report->fixtures++;
        else if (r->type == 21)
            c->report->electrical++;
        else if (r->type == 46)
            c->report->flights++;
        else if (r->type == 47)
            c->report->landings++;
        if (c->vertices > MAX_VERTICES)
            return false;
    }
    return true;
}

typedef struct {
    Json *wall;
    double offset, distance;
    int beyond;
    bool filled;
} ExitWall;

// Validate both sides of the landing before changing either wall.
static void passages(Chief *c, Faces *upper, int room, V top, V dir, double width) {
    Room *landingRoom = upper->room + room;
    if (landingRoom->n != 4 ||
        (landingRoom->tag &&
         !matches(text(landingRoom->tag, "name"),
                  "~stairs~|~stair~|~stairwell~|~landing~|~hall~|~hallway~|~corridor~|~bridge~")))
        return;
    ExitWall ends[2];
    int n = 0;
    double clear = width;
    Json *ops = get(c->p, "openings");
    for (int j = 0; j < upper->edges; j++) {
        Stretch e = upper->edge[j];
        if (e.left != room && e.right != room)
            continue;
        Json *w = e.wall;
        V a = pt(w, "a"), u = unit(vec(w));
        double alignment = fabs(dot(u, dir));
        bool side = alignment > .9999;
        if (is(w, "kind", "divider"))
            return;
        double s0 = dist(a, e.a), s1 = dist(a, e.b);
        if (s1 < s0) {
            double t = s0;
            s0 = s1;
            s1 = t;
        }
        Json *existing = NULL;
        EACH (ops, k) {
            Json *o = at(ops, k);
            if (!is(o, "wallId", id(w)))
                continue;
            double pos = num(o, "offset"), half = num(o, "width") / 2;
            if (pos + half <= s0 || pos - half >= s1)
                continue;
            if (side && is(o, "kind", "window"))
                continue;
            if (side || existing || is(o, "kind", "window") || num(o, "sill") > 0 || num(o, "height") < 78)
                return;
            existing = o;
        }
        if (side)
            continue;
        Json *type = find_id(get(c->p, "wallTypes"), text(w, "typeId"));
        if (alignment > .01 || n >= 2 || (*text(w, "kind") && !is(w, "kind", "wall")) ||
            !is(type, "use", "interior"))
            return;
        double off = cross(sub(top, a), dir) / cross(u, dir);
        if (fabs(s1 - s0 - width) > 12 || fabs(off - (s0 + s1) / 2) > 4)
            return;
        if (existing)
            clear = fmin(clear, num(existing, "width") - 2 * fabs(num(existing, "offset") - off));
        else {
            if (num(w, "height") < 80)
                return;
            clear = fmin(clear, 2 * fmin(off - s0, s1 - off) - num(w, "thickness") - 2);
        }
        ends[n++] = (ExitWall){w, off, dot(sub(along(w, off), top), dir), e.left == room ? e.right : e.left,
                               existing != NULL};
    }
    if (n != 2 || clear < 32 - 1e-6)
        return;
    if (ends[0].distance > ends[1].distance) {
        ExitWall t = ends[0];
        ends[0] = ends[1];
        ends[1] = t;
    }
    int other = ends[1].beyond;
    if (fabs(ends[0].distance) > num(ends[0].wall, "thickness") / 2 + 6 ||
        !between(ends[1].distance, 30, fmin(120, width * 2.5)) || other < 0 || other == room ||
        is(upper->room[other].tag, "type", "open-below"))
        return;
    for (int i = 0; i < 2; i++)
        if (!ends[i].filled) {
            Json *o = create(c->p, "openings", NULL);
            setstr(o, "wallId", id(ends[i].wall));
            setstr(o, "kind", "opening");
            setstr(o, "style", "opening-wrapped");
            setnum(o, "offset", ends[i].offset);
            setnum(o, "width", floor(clear + 1e-6));
            setnum(o, "height", fmin(84, num(ends[i].wall, "height")));
            setnum(o, "sill", 0);
            c->report->passages++;
        }
}
static int arrival_room(Faces *f, V p) {
    int index = room_at(f, p);
    if (index >= 0)
        return index;
    for (int i = 0; i < f->edges; i++) {
        Stretch *e = f->edge + i;
        if (dist(p, closest(p, e->a, e->b)) < .01 && (e->left >= 0 || e->right >= 0))
            return e->left >= 0 ? e->left : e->right;
    }
    return -1;
}
static void marked_stair(Chief *c, Storey *l, Faces *lower, Faces *upper, int index, V up, V down) {
    Room *r = lower->room + index;
    if (r->n != 4)
        return;
    V axis = {0};
    for (int i = 0; i < 4; i++) {
        V edge = sub(r->p[(i + 1) % 4], r->p[i]), next = sub(r->p[(i + 2) % 4], r->p[(i + 1) % 4]);
        if (fabs(dot(unit(edge), unit(next))) > .01)
            return;
        if (length(edge) > length(axis))
            axis = edge;
    }
    axis = mul(unit(axis), dot(axis, sub(down, up)) < 0 ? -1 : 1);
    V across = perp(axis);
    double start = INFINITY, end = -INFINITY, left = INFINITY, right = -INFINITY;
    // The clear width comes from finished surfaces. The run extends to the wall centerlines.
    for (int i = 0; i < 4; i++) {
        double side = dot(r->p[i], across);
        left = fmin(left, side);
        right = fmax(right, side);
    }
    for (int i = 0; i < lower->edges; i++) {
        Stretch *e = lower->edge + i;
        if (e->left != index && e->right != index)
            continue;
        start = fmin(start, fmin(dot(e->a, axis), dot(e->b, axis)));
        end = fmax(end, fmax(dot(e->a, axis), dot(e->b, axis)));
    }
    double width = right - left, run = end - start;
    if (!between(width, 24, 96) || !between(run, 1.5 * width, 480) || dot(up, axis) > start + .4 * run ||
        dot(down, axis) < start + .6 * run || fabs(dot(sub(up, down), across)) > width / 3)
        return;
    double rise = num(l[1].level, "elevation") - num(l->level, "elevation");
    double minSteps = ceil(rise / 7.75), steps = fmin(fmax(minSteps, round(rise / 6.75)), floor(run / 10) + 1);
    if (minSteps < 2 || steps < minSteps || run / (steps - 1) > 18)
        return;
    V base = add(mul(axis, start), mul(across, (left + right) / 2)), top = add(base, mul(axis, run));
    int arrival = arrival_room(upper, top);
    if (arrival < 0)
        return;
    Json *o = stair(c, l, base, axis, width, rise, false);
    // A stair inferred from floor markers should follow later changes in storey height.
    unset(o, "rise");
    setnum(o, "risers", steps);
    setnum(o, "tread", run / (steps - 1));
    setbool(o, "reconstructed", true);
    setbool(o, "autoStairwell", true);
    setstr(o, "displayAbove", "always");
    c->report->rebuilt_stairs++;
    passages(c, upper, arrival, top, axis, width);
    Json *walls = get(c->p, "walls"), *ops = get(c->p, "openings");
    for (int i = l[1].start_wall; i < l[1].end_wall; i++) {
        Json *w = at(walls, i);
        if (is(w, "kind", "divider") || fabs(dot(unit(vec(w)), axis)) > .1)
            continue;
        V a = pt(w, "a"), q = closest(top, a, pt(w, "b"));
        if (dist(top, q) > num(w, "thickness") / 2 + 6)
            continue;
        double off = dist(a, q);
        bool exit_found = false;
        EACH (ops, k) {
            Json *pass = at(ops, k);
            if (is(pass, "wallId", id(w)) && !is(pass, "kind", "window") && num(pass, "sill") == 0 &&
                fabs(num(pass, "offset") - off) < num(pass, "width") / 2) {
                exit_found = true;
                break;
            }
        }
        if (!exit_found) {
            c->report->blocked++;
            break;
        }
    }
}
static void rebuild_stairs(Chief *c, Storey *l, Faces *lower, Faces *upper) {
    if (lower->limited || upper->limited)
        return;
    Json *stairs = get(c->p, "stairs"), *notes = get(c->p, "annotations");
    EACH (stairs, i)
        if (is(at(stairs, i), "levelId", id(l->level)) && is(at(stairs, i), "type", "straight"))
            return;
    typedef struct {
        int n, sign;
        V up, down;
    } Marks;
    int before = c->report->rebuilt_stairs, up = 0, down = 0;
    Marks *marks = resize(NULL, ((size_t)lower->n + 1) * sizeof(Marks));
    memset(marks, 0, (size_t)lower->n * sizeof(Marks));
    EACH (notes, i) {
        Json *note0 = at(notes, i);
        if (!is(note0, "levelId", id(l->level)))
            continue;
        int sign = stair_mark(text(note0, "text"));
        if (!sign)
            continue;
        if (sign > 0)
            up++;
        else
            down++;
        V p = add(pt(note0, "at"), v(0, num(note0, "size") / 2));
        int j = room_at(lower, p);
        if (j < 0)
            continue;
        marks[j].n++;
        marks[j].sign += sign;
        if (sign > 0)
            marks[j].up = p;
        else
            marks[j].down = p;
    }
    for (int i = 0; i < lower->n; i++)
        if (marks[i].n == 2 && !marks[i].sign)
            marked_stair(c, l, lower, upper, i, marks[i].up, marks[i].down);
    if (up && down)
        c->report->unresolved += up + down - 2 * (c->report->rebuilt_stairs - before);
    free(marks);
}

static bool convert_plan(Chief *c, Record *file, int start) {
    if (!index_records(c, file, start))
        return false;
    c->report->error = too_large;
    wall_types(c, file);
    c->walls = resize(NULL, MAX_WALLS * sizeof(Wall));
    bool found = collect_floors(c, file);
    if (c->sheet && c->nfloors <= 1 && !c->nwalls) {
        c->report->error = L"Choose a .plan drawing instead of a .layout sheet.";
        return false;
    }
    if (!found)
        return false;
    c->p = copy(get(at(get(app.lib.data, "templates"), 0), "plan"));
    if (!c->p) {
        c->report->error = L"The blank drawing template is missing.";
        return false;
    }
    put(c->p, "levels", node(ARRAY));
    setbool(settings(c->p), "autoRoof", false);
    if (isfinite(c->pitch))
        setnum(settings(c->p), "roofPitch", c->pitch);
    c->custom = resize(NULL, ((size_t)c->nwalls + 1) * sizeof *c->custom);
    c->uses = node(OBJECT);
    setnum(settings(c->p), "floorThickness", 12);
    levels(c);
    for (int i = 0; i < c->nfloors; i++) {
        Storey *l = c->floors + i;
        if (!build_walls(c, l) || !furnishings(c, l))
            return false;
    }
    chief_defaults(c);
    static const char *contents[] = {"walls",     "objects",    "stairs",    "annotations",
                                     "cadShapes", "dimensions", "roofPlanes"};
    bool any = false;
    for (int i = 0; i < COUNT(contents); i++)
        if (count(get(c->p, contents[i])))
            any = true;
    Faces previous = {0};
    for (int i = 0; i < c->nfloors; i++) {
        Storey *l = c->floors + i;
        Faces current = detect(c->p, id(l->level));
        room_labels(c, l, &current);
        if (i)
            rebuild_stairs(c, l - 1, &previous, &current);
        free_faces(&previous);
        previous = current;
    }
    free_faces(&previous);
    if (!any && !count(get(c->p, "annotations"))) {
        c->report->error = L"No supported drawing objects were found in this .plan file.";
        return false;
    }
    Json *planes = get(c->p, "roofPlanes");
    if (!count(planes) && isfinite(c->pitch) && c->nwalls) {
        rebuild_roofs(c->p, NULL, NULL);
        c->report->rebuilt_roofs = count(planes);
    }
    c->report->error = NULL;
    return true;
}
static void header_value(const char *s, wchar_t *out, int size) {
    while (isspace((unsigned char)*s))
        s++;
    int i = 0;
    while (s[i] && i < size - 1) {
        out[i] = (unsigned char)s[i] < 32 ? L' ' : (wchar_t)s[i];
        i++;
    }
    while (i && out[i - 1] == L' ')
        i--;
    out[i] = 0;
}
static int metadata(Record *file, int start, ChiefReport *report, bool *sheet) {
    unsigned count0 = u32(file, start);
    if (count0 == 0 || count0 > 64)
        return start;
    int pos = start + 4;
    const char *values[3] = {0};
    const char *names[] = {"File Path", "Product", "Build"};
    for (unsigned i = 0; i < count0; i++) {
        const char *key = string_at(file, pos, 128);
        if (!key)
            return start;
        pos += 5 + (int)strlen(key);
        const char *value = string_at(file, pos, 512);
        if (!value)
            return start;
        pos += 5 + (int)strlen(value);
        while (isspace((unsigned char)*key))
            key++;
        bool last = !_strnicmp(key, "Last Save ", 10);
        if (!last && _strnicmp(key, "First Save ", 11))
            continue;
        key += last ? 10 : 11;
        size_t n = strlen(key);
        while (n && (key[n - 1] == ':' || isspace((unsigned char)key[n - 1])))
            n--;
        for (int j = 0; j < COUNT(names); j++)
            if ((last || !values[j]) && strlen(names[j]) == n && !_strnicmp(names[j], key, n))
                values[j] = value;
    }
    if (values[0]) {
        const char *ext = strrchr(values[0], '.');
        *sheet = ext && !_strnicmp(ext, ".layout", 7) && !ext[7 + strspn(ext + 7, " \r\t\n")];
    }
    if (values[1])
        header_value(values[1], report->product, COUNT(report->product));
    if (values[2])
        header_value(values[2], report->build, COUNT(report->build));
    return pos;
}
Json *parse_chief(const BYTE *bytes, size_t size, ChiefReport *report) {
    *report = (ChiefReport){.error = L"Choose a valid Chief Architect .plan file."};
    if (!bytes || size < 16 || bytes[0] != 1 || bytes[1] != 0xca)
        return NULL;
    if (size > LIMIT) {
        report->error = too_large;
        return NULL;
    }
    Record file = {.p = bytes, .len = (int)size};
    report->version = u32(&file, 2);
    unsigned thumbnail = u32(&file, 6);
    if (thumbnail > size - 10) {
        report->error = L"This .plan file is truncated.";
        return NULL;
    }
    Chief c = {.report = report, .pitch = NAN};
    int start = metadata(&file, 10 + (int)thumbnail, report, &c.sheet);
    bool ok = convert_plan(&c, &file, start);
    free(c.records);
    free(c.definitions);
    free(c.walls);
    free(c.custom);
    drop(c.uses);
    if (!ok) {
        drop(c.p);
        return NULL;
    }
    return c.p;
}
Json *read_chief(const wchar_t *path, ChiefReport *report) {
    *report = (ChiefReport){.error = L"Unable to read the .plan file."};
    FILE *f = _wfopen(path, L"rb");
    if (!f)
        return NULL;
    int64_t size = _filelengthi64(_fileno(f));
    Json *p = NULL;
    if (size > LIMIT)
        report->error = too_large;
    else if (size > 0) {
        BYTE *bytes = resize(NULL, (size_t)size);
        if (fread(bytes, 1, (size_t)size, f) == (size_t)size)
            p = parse_chief(bytes, (size_t)size, report);
        free(bytes);
    }
    fclose(f);
    return p;
}

static void report_line(wchar_t *out, const wchar_t *format, ...) {
    size_t n = wcslen(out);
    va_list arguments;
    va_start(arguments, format);
    _vsnwprintf_s(out + n, 2048 - n, _TRUNCATE, format, arguments);
    va_end(arguments);
}
void chief_summary(const ChiefReport *r, Json *p, wchar_t out[2048]) {
    out[0] = 0;
    if (!p)
        report_line(out, L"%ls", r->error ? r->error : L"Unable to import this .plan drawing.");
    else {
        Json *ops = get(p, "openings");
        int doors = 0, windows = 0;
        EACH (ops, i) {
            doors += is(at(ops, i), "kind", "door");
            windows += is(at(ops, i), "kind", "window");
        }
        report_line(out, L"Import as a new plan?\n\n%ls%ls%ls (format %u)\n",
                    *r->product ? r->product : L"Chief Architect", *r->build ? L", build " : L"", r->build,
                    r->version);
        report_line(out, L"%d floors, %d walls, %d custom wall types, %d named rooms\n",
                    count(get(p, "levels")), r->walls, r->custom_types, r->rooms);
        report_line(out, L"%d doors, %d windows, %d other openings\n", doors, windows,
                    count(ops) - doors - windows - r->passages);
        report_line(out, L"%d cabinets, %d fixtures and furnishings, %d electrical items\n", r->cabinets,
                    r->fixtures, r->electrical);
        report_line(out, L"%d roof planes, %d stair flights, %d landings\n",
                    count(get(p, "roofPlanes")) - r->rebuilt_roofs, r->flights, r->landings);
        report_line(out, L"%d dimensions, %d notes, %d CAD items", count(get(p, "dimensions")),
                    count(get(p, "annotations")), count(get(p, "cadShapes")));
    }
    if (r->skipped) {
        report_line(out, L"\n\nSkipped %d records", r->skipped);
        int n = 0;
        for (int i = 0; i < COUNT(categories); i++)
            if (r->omitted[i]) {
                report_line(out, n % 4 ? L", %ls (%d)" : L"\n%ls (%d)", categories[i].label, r->omitted[i]);
                n++;
            }
    }
    if (!p)
        return;
    report_line(out, L"\n");
    if (r->unknown_types)
        report_line(out, L"\nUsed default construction for %d walls.", r->unknown_types);
    if (r->shifted)
        report_line(out, L"\nMoved the drawing closer to the origin.");
    if (r->molding_varies)
        report_line(out, L"\nBase sizes vary. The first floor with base molding sets the default.");
    if (r->fitted)
        report_line(out, L"\nAdjusted %d openings to fit. Check their sizes and positions.", r->fitted);
    if (r->rebuilt_roofs)
        report_line(out,
                    L"\nEstimated %d roof planes from wall outlines at %.4g in 12. Check overhangs and gables.",
                    r->rebuilt_roofs, num(settings(p), "roofPitch"));
    if (r->rebuilt_stairs)
        report_line(out, L"\nEstimated %d stair flights and %d landing passages from UP and DN marks.",
                    r->rebuilt_stairs, r->passages);
    if (r->blocked)
        report_line(out, L"\nA wall crosses a stair exit. Check the upper landing.");
    if (r->unresolved)
        report_line(out, L"\nKept %d unmatched stair marks as notes.", r->unresolved);
    report_line(out, L"\nCheck styles, dimensions, door swings and materials. Terrain is omitted.");
}
