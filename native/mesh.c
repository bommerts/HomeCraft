#include "exchange.h"
#include <wincrypt.h>
#include <io.h>
#include <float.h>

/* 3D Studio uses 16-bit local indices. Emit complete batches of triangles
   and keep the palette shared by all objects, even when a floor spans batches. */
enum { STUDIO_BATCH = 65535 / 3 };
typedef struct {
    uint32_t rgb;
    float xyz[9];
} StudioFace;
typedef struct {
    StudioFace batch[STUDIO_BATCH];
    BYTE defined[1 << 21]; // one bit per possible RGB color
    unsigned n, objects, colors;
} Studio;
static void write16(FILE *f, uint16_t value) {
    fwrite(&value, sizeof value, 1, f);
}
static void write32(FILE *f, uint32_t value) {
    fwrite(&value, sizeof value, 1, f);
}
static void chunk(FILE *f, uint16_t id0, uint32_t size) {
    write16(f, id0);
    write32(f, size);
}
static void studio_name(FILE *f, uint32_t rgb) {
    char name[8];
    snprintf(name, sizeof name, "C%06X", rgb);
    fwrite(name, 1, sizeof name, f);
}
static void studio_color(FILE *f, uint16_t tag, uint32_t rgb, double scale) {
    chunk(f, tag, 15);
    chunk(f, 0x11, 9);
    for (int i = 16; i >= 0; i -= 8)
        fputc((int)round(((rgb >> i) & 255) * scale), f);
}
static void studio_material(FILE *f, uint32_t rgb) {
    chunk(f, 0xafff, 85);
    chunk(f, 0xa000, 14);
    studio_name(f, rgb);
    studio_color(f, 0xa010, rgb, .2);
    studio_color(f, 0xa020, rgb, 1);
    studio_color(f, 0xa030, 0x303030, 1);
    chunk(f, 0xa050, 14);
    chunk(f, 0x0030, 8);
    write16(f, 0);
    chunk(f, 0xa081, 6);
}
static int studio_order(const void *a, const void *b) {
    uint32_t x = ((const StudioFace *)a)->rgb, y = ((const StudioFace *)b)->rgb;
    return (x > y) - (x < y);
}
static bool studio_flush(Studio *s, FILE *f) {
    unsigned n = s->n, groups = 0;
    if (!n)
        return true;
    qsort(s->batch, n, sizeof(StudioFace), studio_order);
    for (unsigned i = 0; i < n; i++) {
        uint32_t rgb = s->batch[i].rgb;
        if (i && s->batch[i - 1].rgb == rgb)
            continue;
        groups++;
        BYTE *byte = s->defined + (rgb >> 3), bit = (BYTE)(1u << (rgb & 7));
        if (!(*byte & bit)) {
            if (++s->colors > 65535)
                return false;
            *byte |= bit;
            studio_material(f, rgb);
        }
    }
    uint32_t verts = 8 + 36 * n, faces = 8 + 8 * n + 16 * groups + 2 * n + 6 + 4 * n,
             mesh = 6 + verts + 54 + faces;
    char name[10];
    snprintf(name, sizeof name, "M%08u", ++s->objects);
    chunk(f, 0x4000, 16 + mesh);
    fwrite(name, 1, sizeof name, f);
    chunk(f, 0x4100, mesh);
    chunk(f, 0x4110, verts);
    write16(f, (uint16_t)(3 * n));
    for (unsigned i = 0; i < n; i++)
        fwrite(s->batch[i].xyz, sizeof(float), 9, f);
    static const float identity[12] = {1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0};
    chunk(f, 0x4160, 54);
    fwrite(identity, sizeof identity, 1, f);
    chunk(f, 0x4120, faces);
    write16(f, (uint16_t)n);
    for (unsigned i = 0; i < n; i++) {
        uint16_t face0[] = {(uint16_t)(3 * i), (uint16_t)(3 * i + 1), (uint16_t)(3 * i + 2), 7};
        fwrite(face0, sizeof face0, 1, f);
    }
    for (unsigned i = 0; i < n;) {
        uint32_t rgb = s->batch[i].rgb;
        unsigned start = i++;
        while (i < n && s->batch[i].rgb == rgb)
            i++;
        chunk(f, 0x4130, 16 + 2 * (i - start));
        studio_name(f, rgb);
        write16(f, (uint16_t)(i - start));
        for (unsigned j = start; j < i; j++)
            write16(f, (uint16_t)j);
    }
    chunk(f, 0x4150, 6 + 4 * n);
    for (unsigned i = 0; i < n; i++)
        write32(f, 1);
    s->n = 0;
    return !ferror(f) && _ftelli64(f) <= 512LL * 1024 * 1024;
}

static double linear(uint32_t byte) {
    double x = (byte & 255) / 255.;
    return x <= .04045 ? x / 12.92 : pow((x + .055) / 1.055, 2.4);
}

/* All exporters consume the same filtered scene in Y-up plan inches. The
   working set is a single batch of triangles and a bounded material book.
   Local geometry goes to a delete-on-close stream so repeated catalog
   parts can share it without losing their placement or texture mapping. */
enum {
    MESH_BATCH = 16384,
    VERTEX_SLOTS = 131072,
    MAX_PARTS = 65536,
    MAX_FINISHES = 8192,
    MAX_MODEL_BYTES = 512 * 1024 * 1024,
    MAX_TRIANGLES = 4000000
};
typedef struct {
    int command;
    const char *name;
    const wchar_t *extension, *filter;
} ModelFormat;
static const ModelFormat formats[] = {{GLB_FILE, "glb", L".glb", L"Binary glTF (*.glb)\0*.glb\0"},
                                      {GLTF_FILE, "gltf", L".gltf", L"glTF (*.gltf)\0*.gltf\0"},
                                      {DAE_FILE, "dae", L".dae", L"COLLADA (*.dae)\0*.dae\0"},
                                      {OBJ_FILE, "obj", L".obj", L"Wavefront OBJ (*.obj)\0*.obj\0"},
                                      {STUDIO_FILE, "3ds", L".3ds", L"3D Studio (*.3ds)\0*.3ds\0"},
                                      {DXF3D_FILE, "dxf", L".dxf", L"3D DXF (*.dxf)\0*.dxf\0"},
                                      {STL_FILE, "stl", L".stl", L"Binary STL (*.stl)\0*.stl\0"},
                                      {USDZ_FILE, "usdz", L".usdz", L"USDZ (*.usdz)\0*.usdz\0"}};
static const ModelFormat *model_format(Json *options) {
    for (int i = 0; i < COUNT(formats); i++)
        if (is(options, "format", formats[i].name))
            return formats + i;
    return NULL;
}
Json *model_options(int command) {
    if (command == MODEL_EXPORT)
        command = GLB_FILE;
    for (int i = 0; i < COUNT(formats); i++) {
        if (command != formats[i].command)
            continue;
        Json *o = node(OBJECT);
        setstr(o, "format", formats[i].name);
        setstr(o, "units", "m");
        setstr(o, "scale", "100");
        setstr(o, "dwgVersion", "ACAD2018");
        setstr(o, "version", "AC1018");
        setbool(o, "aci", false);
        setbool(o, "model", true);
        setbool(o, "zip", true);
        setbool(o, "terrain", true);
        setbool(o, "furniture", true);
        setbool(o, "roof", true);
        setbool(o, "visibleOnly", true);
        return o;
    }
    return NULL;
}
static bool archive_model(Json *o) {
    return (is(o, "format", "obj") || is(o, "format", "dae")) && flag(o, "zip");
}
static bool model_size_ok(FILE *f) {
    int64_t pos = _ftelli64(f);
    return !ferror(f) && pos >= 0 && pos <= MAX_MODEL_BYTES;
}
static void extend_model(ModelBounds *b, V3 a) {
    b->lo = (V3){fmin(b->lo.x, a.x), fmin(b->lo.y, a.y), fmin(b->lo.z, a.z)};
    b->hi = (V3){fmax(b->hi.x, a.x), fmax(b->hi.y, a.y), fmax(b->hi.z, a.z)};
}
typedef struct {
    uint32_t rgb;
    int map, image;
    double opacity, metal, rough;
    uint32_t glow;
    double strength;
    bool alpha;
    int first, last;
    long start, size;
} Finish;
typedef struct {
    V3 p[3], n;
    V uv[3];
    int next;
} ModelFace;
typedef struct {
    float xyz[3], n[3], uv[2];
} Vertex;
_Static_assert(sizeof(Vertex) == 8 * sizeof(float), "Vertex data must have no padding");
typedef struct {
    char group[192];
    V3 origin;
    int material, geometry, mesh, next;
} Piece;
typedef struct {
    uint64_t key;
    long start;
    int n, indices, next, offset, first, accessor;
    bool textured;
    float lo[3], hi[3];
} Geometry;
typedef struct {
    ModelFace faces[MESH_BATCH];
    Vertex v[3 * MESH_BATCH];
    uint16_t index[3 * MESH_BATCH];
    uint16_t slots[VERTEX_SLOTS];
    int used[3 * MESH_BATCH], material[MAX_FINISHES], by_hash[MAX_PARTS], paint[MAX_FINISHES * 2];
    int n, colors;
} Work;
typedef struct {
    Json *options, *p;
    MaterialBook book;
    ModelBounds bounds;
    bool fail, measuring, skip, textures, terrain, furniture, roof;
    int cmd;
    char group[192];
    Json *source;
    Work *work;
    Piece *pieces;
    Geometry *geometry;
    Finish *finishes;
    int count, unique, materials, images;
    FILE *store;
} Model;

static uint64_t hash_bytes(uint64_t h, const void *ptr, size_t size) {
    const BYTE *p = ptr;
    while (size--)
        h = (h ^ *p++) * UINT64_C(1099511628211);
    return h;
}
static bool read_geometry(Model *m, int index) {
    Geometry g = m->geometry[index];
    Work *w = m->work;
    return !fseek(m->store, g.start, SEEK_SET) && fread(w->v, sizeof(Vertex), g.n, m->store) == (size_t)g.n &&
           fread(w->index, sizeof(uint16_t), g.indices, m->store) == (size_t)g.indices;
}
static bool matches(FILE *f, const void *data, size_t size) {
    BYTE buf[8192];
    const BYTE *p = data;
    while (size) {
        size_t n = size < sizeof buf ? size : sizeof buf;
        if (fread(buf, 1, n, f) != n || memcmp(p, buf, n))
            return false;
        size -= n;
        p += n;
    }
    return true;
}
static int store_geometry(Model *m, Geometry *g) {
    Work *w = m->work;
    size_t vertices = (size_t)g->n * sizeof(Vertex), indices = (size_t)g->indices * sizeof(uint16_t);
    uint64_t h = hash_bytes(UINT64_C(14695981039346656037), w->v, vertices);
    g->key = hash_bytes(h, w->index, indices);
    int slot = (int)(g->key & (MAX_PARTS - 1));
    FILE *f = m->store;
    for (int i = w->by_hash[slot] - 1; i >= 0; i = m->geometry[i].next) {
        Geometry *candidate = m->geometry + i;
        if (candidate->key != g->key || candidate->n != g->n || candidate->indices != g->indices)
            continue;
        if (fseek(f, candidate->start, SEEK_SET))
            return -1;
        bool equal = matches(f, w->v, vertices) && matches(f, w->index, indices);
        if (ferror(f) || fseek(f, 0, SEEK_END))
            return -1;
        if (equal)
            return i;
    }
    if (m->unique % 256 == 0)
        m->geometry = resize(m->geometry, sizeof *m->geometry * ((size_t)m->unique + 256));
    g->start = ftell(f);
    if (g->start < 0 || (size_t)g->start + vertices + indices > MAX_MODEL_BYTES ||
        fwrite(w->v, 1, vertices, f) != vertices || fwrite(w->index, 1, indices, f) != indices)
        return -1;
    g->next = w->by_hash[slot] - 1;
    m->geometry[m->unique] = *g;
    w->by_hash[slot] = m->unique + 1;
    return m->unique++;
}
static int weld_vertex(Work *w, Geometry *g, Vertex vertex) {
    uint64_t hash = hash_bytes(UINT64_C(14695981039346656037), &vertex, sizeof vertex);
    int s = (int)((hash ^ (hash >> 32)) & (VERTEX_SLOTS - 1));
    while (w->slots[s]) {
        int i = w->slots[s] - 1;
        if (!memcmp(&vertex, w->v + i, sizeof vertex))
            return i;
        s = (s + 1) & (VERTEX_SLOTS - 1);
    }
    int index = g->n++;
    for (int k = 0; k < 3; k++) {
        float v0 = vertex.xyz[k];
        if (!index || v0 < g->lo[k])
            g->lo[k] = v0;
        if (!index || v0 > g->hi[k])
            g->hi[k] = v0;
    }
    w->v[index] = vertex;
    w->slots[s] = (uint16_t)(index + 1);
    w->used[index] = s;
    return index;
}
static void flush_parts(Model *m) {
    Work *w = m->work;
    if (m->fail || !w || !w->n)
        return;
    for (int j = 0; j < w->colors; j++) {
        int color0 = w->material[j];
        Finish *mat = m->finishes + color0;
        if (m->count >= MAX_PARTS || mat->first < 0 || mat->first >= w->n) {
            m->fail = true;
            return;
        }
        Geometry g = {0};
        V3 start = w->faces[mat->first].p[0];
        for (int i = mat->first; i >= 0; i = w->faces[i].next) {
            ModelFace *t = w->faces + i;
            for (int c = 0; c < 3; c++) {
                V3 pos = plus(t->p[c], times(start, -1));
                Vertex v0 = {{(float)pos.x, (float)pos.y, (float)pos.z},
                             {(float)t->n.x, (float)t->n.y, (float)t->n.z},
                             {(float)t->uv[c].x, (float)t->uv[c].y}};
                w->index[g.indices++] = (uint16_t)weld_vertex(w, &g, v0);
            }
        }
        mat->first = mat->last = -1;
        for (int k = 0; k < g.n; k++)
            w->slots[w->used[k]] = 0;
        int gi = store_geometry(m, &g);
        if (gi < 0) {
            m->fail = true;
            return;
        }
        if (m->count % 256 == 0)
            m->pieces = resize(m->pieces, ((size_t)m->count + 256) * sizeof *m->pieces);
        Piece *piece = m->pieces + m->count++;
        *piece = (Piece){.material = color0, .origin = start, .geometry = gi};
        strcpy(piece->group, m->group);
    }
    w->colors = w->n = 0;
}
/* The live renderer caches images for repeated drawing. An export needs
   each image only once. Store the encoded PNG alongside the geometry and
   release its pixels before preparing the next material. */
static bool stage_texture(Model *m, Finish *mat) {
    FILE *f = m->store;
    MaterialMap *t = m->book.maps + mat->map;
    Json *options = node(OBJECT);
    setbool(options, "alpha", mat->alpha);
    mat->start = ftell(f);
    bool ok = encode_pixels(f, (BYTE *)t->pixels, t->width, t->height, options);
    drop(options);
    mat->size = ftell(f) - mat->start;
    free(t->pixels);
    free(t->relief);
    t->pixels = NULL;
    t->relief = NULL;
    t->prepared = false;
    m->book.bytes = 0;
    return ok && model_size_ok(f) && mat->size > 0;
}
static int finish_index(Model *m, uint32_t rgb, int map, bool glass) {
    Work *w = m->work;
    int h = (int)(((rgb * 2654435761u) ^ ((unsigned)(map + 1) * 65537u) ^ (glass ? 0x871u : 0u)) &
                  (MAX_FINISHES * 2 - 1));
    while (w->paint[h]) {
        int i = w->paint[h] - 1;
        Finish *f = m->finishes + i;
        if (f->map == map && f->rgb == rgb && (map >= 0 || (f->opacity < 1) == glass))
            return i;
        h = (h + 1) & (MAX_FINISHES * 2 - 1);
    }
    if (m->materials >= MAX_FINISHES)
        return -1;
    if (m->materials % 128 == 0)
        m->finishes = resize(m->finishes, ((size_t)m->materials + 128) * sizeof *m->finishes);
    Finish *f = m->finishes + m->materials;
    *f = (Finish){
        .rgb = rgb, .map = map, .image = -1, .rough = .85, .opacity = glass ? .28 : 1, .first = -1, .last = -1};
    if (map >= 0) {
        MaterialMap *t = m->book.maps + map;
        f->opacity = t->opacity;
        if (t->transmission > .01 && f->opacity > .9)
            f->opacity *= 1 - .75 * t->transmission;
        f->rough = t->rough;
        f->metal = t->metal;
        f->glow = t->light;
        f->strength = t->glow;
        if (m->textures && prepare_map(&m->book, map, m->p,
                                       !strncmp(text(t->def, "texture"), "asset:", 6) ? 1024 : 512, false)) {
            f->image = m->images++;
            for (int i = 0; i < t->width * t->height; i++)
                if ((t->pixels[i] >> 24) != 255) {
                    f->alpha = true;
                    break;
                }
            if (!stage_texture(m, f))
                return -1;
        }
    }
    w->paint[h] = m->materials + 1;
    return m->materials++;
}

static void model_face(void *ctx, V3 a, V3 b, V3 c, uint32_t rgb) {
    Model *m = ctx;
    if (m->fail || m->skip)
        return;
    V3 n = normal3(plus(b, times(a, -1)), plus(c, times(a, -1)));
    double n2 = dot3(n, n);
    if (n2 < 1e-16)
        return;
    if (!isfinite(n2) || !(dot3(a, a) + dot3(b, b) + dot3(c, c) < 1e26) ||
        m->bounds.triangles >= MAX_TRIANGLES) {
        m->fail = true;
        return;
    }
    if (!m->bounds.triangles)
        m->bounds.lo = m->bounds.hi = a;
    m->bounds.triangles++;
    extend_model(&m->bounds, a);
    extend_model(&m->bounds, b);
    extend_model(&m->bounds, c);
    if (m->measuring)
        return;

    bool glass = (rgb & 0x80000000u) != 0;
    int map = -1;
    bool card = false;
    if ((rgb & SURFACE_CODE) && SURFACE_INDEX(rgb) < m->book.count) {
        FinishRef *ref = m->book.refs + SURFACE_INDEX(rgb);
        map = ref->map;
        rgb = ref->rgb;
        if (map >= 0)
            glass = false;
        Json *props = get(ref->owner, "props");
        card = is(props, "render", "image") && !strncmp(text(ref->owner, "catalogId"), "plant-", 6);
    }
    int index = finish_index(m, rgb & 0xffffff, map, glass);
    if (index < 0) {
        m->fail = true;
        return;
    }
    Finish *f = m->finishes + index;
    Work *w = m->work;
    if (f->first < 0) {
        w->material[w->colors++] = index;
        f->first = w->n;
    } else
        w->faces[f->last].next = w->n;
    f->last = w->n;
    ModelFace *t = w->faces + w->n++;
    *t = (ModelFace){.p = {a, b, c}, .n = times(n, 1 / sqrt(n2)), .next = -1};
    if (f->image >= 0) {
        for (int i = 0; i < 3; i++) {
            t->uv[i] = card ? card_uv(t->p[i], t->n, a, b, c) : texture_uv(m->book.maps + map, t->p[i], t->n);
            if (!isfinite(t->uv[i].x + t->uv[i].y))
                m->fail = true;
        }
    }
    if (w->n == MESH_BATCH)
        flush_parts(m);
}
static void model_glass(void *ctx, V3 a, V3 b, V3 c, uint32_t rgb) {
    model_face(ctx, a, b, c, rgb | 0x80000000u);
}
static bool site_layer(const char *layer) {
    static const char *prefix[] = {"terrain",   "site",   "ground",   "plants", "landscap",
                                   "hardscape", "paving", "driveway", "lawn",   "fence"};
    for (int i = 0; i < COUNT(prefix); i++)
        if (!strncmp(layer, prefix[i], strlen(prefix[i])))
            return true;
    return false;
}
static bool furniture_layer(const char *layer) {
    static const char *names[] = {"objects",  "furniture", "cabinets", "appliances", "plumbing",   "electrical",
                                  "lighting", "hvac",      "fixtures", "decor",      "fireplaces", "millwork"};
    for (int i = 0; i < COUNT(names); i++)
        if (SAME(layer, names[i]))
            return true;
    return false;
}
static void safe_token(char *s) {
    for (; *s; s++)
        if (!((*s >= 'A' && *s <= 'Z') || (*s >= 'a' && *s <= 'z') || (*s >= '0' && *s <= '9') || *s == '-' ||
              *s == '.'))
            *s = '_';
}
static void part_group(void *ctx, Json *level, Json *owner, const char *layer) {
    Model *m = ctx;
    if (m->fail)
        return;
    bool site = site_layer(layer), roof = !strncmp(layer, "roof", 4);
    bool item = *text(owner, "catalogId") && !get(owner, "wallId");
    m->skip = site ? !m->terrain : roof ? !m->roof : (item || furniture_layer(layer)) && !m->furniture;
    if (m->measuring || m->skip)
        return;
    const char *name = object_layer(m->p, owner, layer);
    Json *def = !strncmp(name, "user:", 5) ? find_id(get(m->p, "userLayers"), name + 5)
                                           : find_id(get(app.lib.data, "layers"), name);
    const char *label = text(def, "name"), *floor0 = text(level, "name");
    char group[192];
    format_utf8(group, sizeof group, "%.88s_%.88s", *floor0 ? floor0 : "House", *label ? label : name);
    safe_token(group);
    // Separate repeated objects at their local origins, even on the same layer.
    Json *source = item || get(owner, "wallId") ? owner : NULL;
    if (!SAME(group, m->group) || source != m->source)
        flush_parts(m);
    m->source = source;
    strcpy(m->group, group);
}
static void build_model(Model *m) {
    Json *o = m->options;
    bool all = !option(o, "visibleOnly", true);
    m->p = all ? copy(plan()) : plan();
    if (all) {
        Json *v0 = put(m->p, "layers3d", node(OBJECT)), *user = get(m->p, "userLayers");
        setbool(v0, "plumbing", true);
        setbool(v0, "hvac", true);
        setbool(v0, "framing", true);
        EACH (user, i)
            setbool(at(user, i), "visible3d", true);
    }
    m->terrain = option(o, "terrain", true);
    m->furniture = option(o, "furniture", true);
    m->roof = option(o, "roof", true);
    bool finishes = !m->measuring && m->cmd != STL_FILE;
    m->textures = m->cmd == GLB_FILE || m->cmd == GLTF_FILE || m->cmd == USDZ_FILE || archive_model(o);
    Scene scene = {.lib = app.lib,
                   .plan = m->p,
                   .triangle = model_face,
                   .glass = model_glass,
                   .part = part_group,
                   .user = m,
                   .ceilings = true,
                   .book = finishes ? &m->book : NULL,
                   .skip_terrain = !m->terrain,
                   .only_level = flag(o, "currentFloorOnly") ? level_id() : NULL};
    scene_build(&scene);
    flush_parts(m);
    if (m->book.limited || !m->bounds.triangles)
        m->fail = true;
}
static void free_model(Model *m) {
    if (m->store)
        fclose(m->store);
    if (m->p != plan())
        drop(m->p);
    free_material_book(&m->book);
    free(m->work);
    free(m->finishes);
    free(m->geometry);
    free(m->pieces);
}
bool model_bounds(Json *options, ModelBounds *bounds) {
    Model m = {.options = options, .measuring = true};
    build_model(&m);
    *bounds = m.bounds;
    free_model(&m);
    return !m.fail;
}
static V3 world_point(const Piece *part, const Vertex *p) {
    return plus(part->origin, (V3){p->xyz[0], p->xyz[1], p->xyz[2]});
}
static double model_scale(Json *o) {
    if (is(o, "format", "stl"))
        return 25.4 / clamp(atof(text(o, "scale")), 1, 10000);
    return 1 / dxf_unit(text(o, "units"))->scale;
}
static bool flat_model(FILE *f, Model *m) {
    bool stl = m->cmd == STL_FILE, studio = m->cmd == STUDIO_FILE;
    DxfWriter *dxf = NULL;
    Studio *ds = NULL;
    double scale = model_scale(m->options);
    V3 base = times(plus(m->bounds.lo, m->bounds.hi), .5);
    base.y = m->bounds.lo.y;
    if (stl) {
        char head[80] = "Open Architect, binary STL in millimeters";
        fwrite(head, 1, sizeof head, f);
        write32(f, (uint32_t)m->bounds.triangles);
    } else if (studio) {
        ds = calloc(1, sizeof *ds);
        if (!ds)
            return false;
        chunk(f, 0x4d4d, 0);
        chunk(f, 2, 10);
        write32(f, 3);
        chunk(f, 0x3d3d, 0);
        chunk(f, 0x3d3e, 10);
        write32(f, 3);
        chunk(f, 0x0100, 10);
        float unit = 1;
        fwrite(&unit, sizeof unit, 1, f);
    } else {
        dxf = dxf_begin(m->options);
        if (!dxf_ready(dxf))
            return dxf_finish(dxf, NULL);
    }
    bool ok = true;
    Work *w = m->work;
    for (int i = 0; i < m->count && ok; i++) {
        Piece *part = m->pieces + i;
        Geometry g = m->geometry[part->geometry];
        uint32_t color0 = m->finishes[part->material].rgb;
        if (!read_geometry(m, part->geometry)) {
            ok = false;
            break;
        }
        if (dxf)
            dxf_layer(dxf, part->group, true);
        for (int j = 0; j < g.indices && ok; j += 3) {
            V3 q[3];
            for (int k = 0; k < 3; k++)
                q[k] = world_point(part, w->v + w->index[j + k]);
            if (dxf) {
                ok = dxf_face(dxf, q, color0);
                continue;
            }
            float data[12];
            const float *n = w->v[w->index[j]].n;
            data[0] = n[0];
            data[1] = -n[2];
            data[2] = n[1];
            for (int k = 0; k < 3; k++) {
                V3 pt0 = q[k];
                if (stl) {
                    pt0 = plus(pt0, times(base, -1));
                    pt0.y = fmax(0, pt0.y);
                }
                data[3 * k + 3] = (float)(pt0.x * scale);
                data[3 * k + 4] = (float)(-pt0.z * scale);
                data[3 * k + 5] = (float)(pt0.y * scale);
            }
            if (stl) {
                ok = fwrite(data, sizeof data, 1, f) == 1;
                write16(f, 0);
            } else if (ds) {
                StudioFace *t = ds->batch + ds->n++;
                t->rgb = color0;
                memcpy(t->xyz, data + 3, sizeof t->xyz);
                if (ds->n == STUDIO_BATCH)
                    ok = studio_flush(ds, f);
            } else
                ok = false;
        }
        ok = ok && model_size_ok(f);
    }
    if (dxf)
        return dxf_finish(dxf, ok ? f : NULL);
    if (studio) {
        ok = ok && studio_flush(ds, f);
        free(ds);
        long end = ftell(f);
        if (!ok || end < 42 || end > MAX_MODEL_BYTES || fseek(f, 2, SEEK_SET))
            return false;
        write32(f, (uint32_t)end);
        if (fseek(f, 18, SEEK_SET))
            return false;
        write32(f, (uint32_t)end - 16);
        ok = !fseek(f, 0, SEEK_END);
    }
    return ok && model_size_ok(f);
}

/* Store entries without compression, with aligned payloads for USDZ. Names
   are generated locally, so a plan cannot add paths to the archive. */
typedef struct {
    char name[260];
    uint32_t crc, size, offset;
} Entry;
typedef struct {
    FILE *out;
    Entry *entries;
    int count;
    uint32_t crc_table[256];
} Archive;
static void begin_archive(Archive *a, FILE *out, int entries) {
    a->out = out;
    a->entries = resize(NULL, sizeof(Entry) * (size_t)entries);
    for (uint32_t i = 0; i < 256; i++) {
        uint32_t x = i;
        for (int j = 0; j < 8; j++)
            x = (x >> 1) ^ ((x & 1) ? 0xedb88320u : 0);
        a->crc_table[i] = x;
    }
}
static void zip_header(FILE *f, Entry *e, bool central) {
    uint16_t name = (uint16_t)strlen(e->name);
    uint16_t extra = central ? 0 : (uint16_t)(4 + ((64 - ((e->offset + 34 + name) & 63)) & 63));
    write32(f, central ? 0x02014b50 : 0x04034b50);
    if (central)
        write16(f, 20);
    write16(f, 20);
    write16(f, 0x800);
    write16(f, 0);
    write16(f, 0);
    write16(f, 33);
    write32(f, e->crc);
    write32(f, e->size);
    write32(f, e->size);
    write16(f, name);
    write16(f, extra);
    if (central) {
        write16(f, 0);
        write16(f, 0);
        write16(f, 0);
        write32(f, 0);
        write32(f, e->offset);
    }
    fwrite(e->name, 1, name, f);
    if (extra) {
        write16(f, 0x1986);
        write16(f, (uint16_t)(extra - 4));
        for (int k = 4; k < extra; k++)
            fputc(0, f);
    }
}
static bool zip_file(Archive *a, const char *name, FILE *source, long start, long length) {
    FILE *f = a->out;
    if (!model_size_ok(f) || length <= 0 || length + _ftelli64(f) > MAX_MODEL_BYTES ||
        strlen(name) >= sizeof a->entries[0].name || fseek(source, start, SEEK_SET))
        return false;
    Entry *e = a->entries + a->count++;
    *e = (Entry){.size = (uint32_t)length, .offset = (uint32_t)ftell(f)};
    strcpy(e->name, name);
    zip_header(f, e, false);
    uint32_t crc = 0xffffffffu;
    BYTE bytes[8192];
    while (length > 0) {
        size_t n = (size_t)(length < COUNT(bytes) ? length : COUNT(bytes));
        if (fread(bytes, 1, n, source) != n || fwrite(bytes, 1, n, f) != n)
            return false;
        for (size_t i = 0; i < n; i++)
            crc = (crc >> 8) ^ a->crc_table[(crc ^ bytes[i]) & 255];
        length -= (long)n;
    }
    e->crc = ~crc;
    if (fseek(f, (long)e->offset, SEEK_SET))
        return false;
    zip_header(f, e, false);
    return !fseek(f, 0, SEEK_END) && model_size_ok(f);
}
static bool close_archive(Archive *a, bool ok) {
    FILE *f = a->out;
    if (ok) {
        long offset = ftell(f);
        for (int i = 0; i < a->count; i++)
            zip_header(f, a->entries + i, true);
        long size = ftell(f) - offset;
        write32(f, 0x06054b50);
        write32(f, 0);
        write16(f, (uint16_t)a->count);
        write16(f, (uint16_t)a->count);
        write32(f, (uint32_t)size);
        write32(f, (uint32_t)offset);
        write16(f, 0);
    }
    free(a->entries);
    return ok && model_size_ok(f);
}
static bool export_obj(FILE *obj, FILE *mtl, Model *m, const char *library) {
    fprintf(obj, "# Open Architect, %s, Y up\n", dxf_unit(text(m->options, "units"))->id);
    if (mtl) {
        fprintf(obj, "mtllib %s\n", library);
        for (int i = 0; i < m->materials; i++) {
            Finish *f = m->finishes + i;
            uint32_t c = f->image >= 0 ? 0xffffff : f->rgb;
            double spec = .04 + .96 * f->metal;
            fprintf(mtl,
                    "newmtl mat%d\nKa 0.15 0.15 0.15\nKd %.6g %.6g %.6g\nKs %.6g %.6g %.6g\n"
                    "Ns %.6g\nd %.6g\nillum 2\n",
                    i, ((c >> 16) & 255) / 255., ((c >> 8) & 255) / 255., (c & 255) / 255., spec, spec, spec,
                    (1 - f->rough) * (1 - f->rough) * 1000, f->opacity);
            if (f->strength > 0)
                fprintf(mtl, "Ke %.6g %.6g %.6g\n", linear(f->glow >> 16) * f->strength,
                        linear(f->glow >> 8) * f->strength, linear(f->glow) * f->strength);
            if (f->image >= 0)
                fprintf(mtl, "map_Kd textures/t%d.png\n", f->image);
            fputc('\n', mtl);
        }
        if (!model_size_ok(mtl))
            return false;
    }
    int first = 1, tex = 1;
    double scale = model_scale(m->options);
    Work *w = m->work;
    for (int i = 0; i < m->count; i++) {
        Piece *piece = m->pieces + i;
        Finish *mat = m->finishes + piece->material;
        Geometry *g = m->geometry + piece->geometry;
        if (!read_geometry(m, piece->geometry))
            return false;
        fprintf(obj, "o %s_%d\ng %s\n", piece->group, i, piece->group);
        if (mtl)
            fprintf(obj, "usemtl mat%d\n", piece->material);
        for (int j = 0; j < g->n; j++) {
            Vertex *v0 = w->v + j;
            V3 p = times(world_point(piece, v0), scale);
            fprintf(obj, "v %.11g %.11g %.11g", p.x, p.y, p.z);
            if (!mtl)
                fprintf(obj, " %.6g %.6g %.6g", ((mat->rgb >> 16) & 255) / 255., ((mat->rgb >> 8) & 255) / 255.,
                        (mat->rgb & 255) / 255.);
            fprintf(obj, "\nvn %.9g %.9g %.9g\n", v0->n[0], v0->n[1], v0->n[2]);
            if (mat->image >= 0)
                fprintf(obj, "vt %.9g %.9g\n", v0->uv[0], 1. - v0->uv[1]);
        }
        for (int j = 0; j < g->indices; j += 3) {
            fputc('f', obj);
            for (int k = 0; k < 3; k++) {
                int id0 = w->index[j + k], v0 = first + id0;
                if (mat->image >= 0)
                    fprintf(obj, " %d/%d/%d", v0, tex + id0, v0);
                else
                    fprintf(obj, " %d//%d", v0, v0);
            }
            fputc('\n', obj);
        }
        first += g->n;
        if (mat->image >= 0)
            tex += g->n;
        if (!model_size_ok(obj))
            return false;
    }
    return true;
}

static void collada_source(FILE *f, Work *w, int n, int i, int column) {
    const char *suffix = column == 0 ? "xyz" : column == 1 ? "normal" : "uv";
    int stride = column == 2 ? 2 : 3;
    fprintf(f, "<source id=\"g%d-%s\"><float_array id=\"g%d-%s-a\" count=\"%d\">", i, suffix, i, suffix,
            n * stride);
    for (int j = 0; j < n; j++) {
        Vertex *v0 = w->v + j;
        const float *p = column ? v0->n : v0->xyz;
        if (column == 2)
            fprintf(f, "%.9g %.9g ", v0->uv[0], 1. - v0->uv[1]);
        else
            fprintf(f, "%.9g %.9g %.9g ", p[0], p[1], p[2]);
    }
    fprintf(f, "</float_array><technique_common><accessor source=\"#g%d-%s-a\" count=\"%d\" stride=\"%d\">", i,
            suffix, n, stride);
    for (int k = 0; k < stride; k++)
        fprintf(f, "<param name=\"%c\" type=\"float\"/>", (column == 2 ? "ST" : "XYZ")[k]);
    fputs("</accessor></technique_common></source>\n", f);
}
static bool collada(FILE *f, Model *m) {
    fputs("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
          "<COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\">"
          "<asset><contributor><authoring_tool>Open Architect</authoring_tool></contributor>",
          f);
    SYSTEMTIME now;
    GetSystemTime(&now);
    char stamp[48];
    snprintf(stamp, sizeof stamp, "%04u-%02u-%02uT%02u:%02u:%02uZ", now.wYear, now.wMonth, now.wDay, now.wHour,
             now.wMinute, now.wSecond);
    fprintf(f,
            "<created>%s</created><modified>%s</modified><unit name=\"inch\" meter=\"0.0254\"/>"
            "<up_axis>Y_UP</up_axis></asset>\n",
            stamp, stamp);
    if (m->images) {
        fputs("<library_images>", f);
        for (int i = 0; i < m->images; i++)
            fprintf(f, "<image id=\"img%d\"><init_from>textures/t%d.png</init_from></image>", i, i);
        fputs("</library_images>\n", f);
    }
    fputs("<library_effects>\n", f);
    for (int i = 0; i < m->materials; i++) {
        Finish *mat = m->finishes + i;
        fprintf(f, "<effect id=\"effect%d\"><profile_COMMON>", i);
        if (mat->image >= 0)
            fprintf(f,
                    "<newparam sid=\"surface\"><surface "
                    "type=\"2D\"><init_from>img%d</init_from></surface></newparam>"
                    "<newparam sid=\"sampler\"><sampler2D><source>surface</source></sampler2D></newparam>",
                    mat->image);
        fputs("<technique sid=\"common\"><phong>", f);
        if (mat->strength > 0)
            fprintf(f, "<emission><color>%.6g %.6g %.6g 1</color></emission>",
                    linear(mat->glow >> 16) * mat->strength, linear(mat->glow >> 8) * mat->strength,
                    linear(mat->glow) * mat->strength);
        fputs("<diffuse>", f);
        if (mat->image >= 0)
            fputs("<texture texture=\"sampler\" texcoord=\"UVMap\"/>", f);
        else
            fprintf(f, "<color>%.8g %.8g %.8g 1</color>", linear(mat->rgb >> 16), linear(mat->rgb >> 8),
                    linear(mat->rgb));
        double spec = .04 + .96 * mat->metal;
        fprintf(f,
                "</diffuse><specular><color>%.6g %.6g %.6g 1</color></specular>"
                "<shininess><float>%.6g</float></shininess>",
                spec, spec, spec, 128 * (1 - mat->rough));
        if (mat->opacity < 1)
            fprintf(f,
                    "<transparent opaque=\"A_ONE\"><color>1 1 1 1</color></transparent>"
                    "<transparency><float>%.6g</float></transparency>",
                    mat->opacity);
        fputs("</phong></technique><extra><technique profile=\"GOOGLEEARTH\"><double_sided>1</double_sided>"
              "</technique></extra></profile_COMMON></effect>\n",
              f);
    }
    fputs("</library_effects><library_materials>\n", f);
    for (int i = 0; i < m->materials; i++)
        fprintf(f, "<material id=\"mat%d\" name=\"mat%d\"><instance_effect url=\"#effect%d\"/></material>\n", i,
                i, i);
    fputs("</library_materials><library_geometries>\n", f);
    Work *w = m->work;
    for (int i = 0; i < m->unique; i++) {
        Geometry *g = m->geometry + i;
        if (!read_geometry(m, i))
            return false;
        fprintf(f, "<geometry id=\"g%d\"><mesh>\n", i);
        for (int k = 0; k < (m->images ? 3 : 2); k++)
            collada_source(f, w, g->n, i, k);
        fprintf(f,
                "<vertices id=\"v%d\"><input semantic=\"POSITION\" source=\"#g%d-xyz\"/></vertices>"
                "<triangles count=\"%d\" material=\"surface\"><input semantic=\"VERTEX\" source=\"#v%d\" "
                "offset=\"0\"/>"
                "<input semantic=\"NORMAL\" source=\"#g%d-normal\" offset=\"0\"/>",
                i, i, g->indices / 3, i, i);
        if (m->images)
            fprintf(f, "<input semantic=\"TEXCOORD\" source=\"#g%d-uv\" offset=\"0\" set=\"0\"/>", i);
        fputs("<p>", f);
        for (int j = 0; j < g->indices; j++)
            fprintf(f, "%u ", w->index[j]);
        fputs("</p></triangles></mesh></geometry>\n", f);
        if (!model_size_ok(f))
            return false;
    }
    fputs("</library_geometries><library_visual_scenes><visual_scene id=\"House\">\n", f);
    for (int i = 0; i < m->count; i++) {
        Piece *piece = m->pieces + i;
        V3 p = piece->origin;
        fprintf(f,
                "<node id=\"part%d\" name=\"%s_%d\"><translate>%.12g %.12g %.12g</translate>"
                "<instance_geometry url=\"#g%d\"><bind_material><technique_common>"
                "<instance_material symbol=\"surface\" target=\"#mat%d\">",
                i, piece->group, i, p.x, p.y, p.z, piece->geometry, piece->material);
        if (m->finishes[piece->material].image >= 0)
            fputs("<bind_vertex_input semantic=\"UVMap\" input_semantic=\"TEXCOORD\" input_set=\"0\"/>", f);
        fputs("</instance_material></technique_common></bind_material></instance_geometry></node>\n", f);
    }
    fputs("</visual_scene></library_visual_scenes><scene><instance_visual_scene "
          "url=\"#House\"/></scene></COLLADA>",
          f);
    return model_size_ok(f);
}

static bool align_four(FILE *f, int pad) {
    long pos = ftell(f);
    if (pos < 0)
        return false;
    for (; pos % 4; pos++)
        fputc(pad, f);
    return model_size_ok(f);
}
static bool gltf_data(FILE *bin, Model *m) {
    int meshes = 0;
    for (int i = 0; i < m->count; i++) {
        Piece *p = m->pieces + i;
        Geometry *g = m->geometry + p->geometry;
        g->textured |= m->finishes[p->material].image >= 0;
        int k = g->first - 1;
        while (k >= 0 && m->pieces[k].material != p->material)
            k = m->pieces[k].next;
        if (k >= 0)
            p->mesh = m->pieces[k].mesh;
        else {
            p->mesh = meshes++;
            p->next = g->first - 1;
            g->first = i + 1;
        }
    }
    int accessor = 0;
    for (int i = 0; i < m->unique; i++) {
        Geometry *g = m->geometry + i;
        if (!read_geometry(m, i))
            return false;
        g->offset = ftell(bin);
        g->accessor = accessor;
        accessor += g->textured ? 4 : 3;
        int stride = g->textured ? 32 : 24;
        for (int j = 0; j < g->n; j++) {
            Vertex v0 = m->work->v[j];
            for (int k = 0; k < 3; k++) {
                v0.xyz[k] = (float)(v0.xyz[k] * .0254);
                if (!j || v0.xyz[k] < g->lo[k])
                    g->lo[k] = v0.xyz[k];
                if (!j || v0.xyz[k] > g->hi[k])
                    g->hi[k] = v0.xyz[k];
            }
            if (fwrite(&v0, stride, 1, bin) != 1)
                return false;
        }
        if (fwrite(m->work->index, sizeof(uint16_t), g->indices, bin) != (size_t)g->indices ||
            !align_four(bin, 0))
            return false;
    }
    for (int i = 0; i < m->materials; i++) {
        Finish *mat = m->finishes + i;
        if (mat->image < 0)
            continue;
        if (fseek(m->store, mat->start, SEEK_SET))
            return false;
        mat->start = ftell(bin);
        BYTE buffer[8192];
        for (long left = mat->size; left > 0;) {
            size_t n = left < COUNT(buffer) ? (size_t)left : sizeof buffer;
            if (fread(buffer, 1, n, m->store) != n || fwrite(buffer, 1, n, bin) != n)
                return false;
            left -= (long)n;
        }
        if (!align_four(bin, 0))
            return false;
    }
    return model_size_ok(bin);
}
static bool send_buffer(FILE *f, FILE *bin, bool base64) {
    if (fseek(bin, 0, SEEK_SET))
        return false;
    // Base64 blocks must end on triples except for the last read.
    BYTE block[3 * 2048];
    char encoded[4 * 2048 + 1];
    size_t n;
    while ((n = fread(block, 1, sizeof block, bin)) > 0) {
        if (base64) {
            DWORD size = COUNT(encoded);
            if (!CryptBinaryToStringA(block, (DWORD)n, CRYPT_STRING_BASE64 | CRYPT_STRING_NOCRLF, encoded,
                                      &size) ||
                fwrite(encoded, 1, size, f) != size)
                return false;
        } else if (fwrite(block, 1, n, f) != n)
            return false;
        if (!model_size_ok(f))
            return false;
    }
    return !ferror(bin);
}
static void gltf_material(FILE *f, Model *m, int i) {
    Finish *t = m->finishes + i;
    Json *def = t->map >= 0 ? m->book.maps[t->map].def : NULL;
    const char *name = text(def, "name");
    if (*name && strlen(name) < 512) {
        Json *j = string_value(name);
        char *s = encode(j);
        fprintf(f, "{\"name\":%s,", s);
        free(s);
        drop(j);
    } else
        fprintf(f, "{\"name\":\"Color %06X\",", t->rgb);
    fputs("\"doubleSided\":true,", f);
    if (t->alpha || t->opacity < 1)
        fputs("\"alphaMode\":\"BLEND\",", f);
    if (t->strength > 0) {
        double a = fmin(1, t->strength);
        fprintf(f, "\"emissiveFactor\":[%.7g,%.7g,%.7g],", a * linear(t->glow >> 16), a * linear(t->glow >> 8),
                a * linear(t->glow));
    }
    fputs("\"pbrMetallicRoughness\":{", f);
    if (t->image >= 0)
        fprintf(f, "\"baseColorTexture\":{\"index\":%d},", t->image);
    uint32_t c = t->image >= 0 ? 0xffffff : t->rgb;
    fprintf(f, "\"baseColorFactor\":[%.9g,%.9g,%.9g,%.7g],\"metallicFactor\":%.7g,\"roughnessFactor\":%.7g}}",
            linear(c >> 16), linear(c >> 8), linear(c), t->opacity, t->metal, t->rough);
}
static bool gltf_output(FILE *f, FILE *bin, Model *m) {
    bool glb = m->cmd == GLB_FILE;
    if (!gltf_data(bin, m))
        return false;
    long bytes = ftell(bin);
    if (glb) {
        write32(f, 0x46546c67);
        write32(f, 2);
        write32(f, 0);
        write32(f, 0);
        write32(f, 0x4e4f534a);
    }
    fputs("{\"asset\":{\"version\":\"2.0\",\"generator\":\"Open Architect\"},"
          "\"scene\":0,\"scenes\":[{\"nodes\":[0]}],"
          "\"nodes\":[{\"name\":\"House\",\"children\":[",
          f);
    for (int i = 0; i < m->count; i++)
        fprintf(f, "%s%d", i ? "," : "", i + 1);
    fputs("]}", f);
    for (int i = 0; i < m->count; i++) {
        Piece *p = m->pieces + i;
        V3 t = times(p->origin, .0254);
        fprintf(f, ",{\"name\":\"%s_%d\",\"mesh\":%d,\"translation\":[%.12g,%.12g,%.12g]}", p->group, i,
                p->mesh, t.x, t.y, t.z);
    }
    fputs("],\"meshes\":[", f);
    int next = 0;
    for (int i = 0; i < m->count; i++) {
        Piece *p = m->pieces + i;
        if (p->mesh != next)
            continue;
        next++;
        Geometry *g = m->geometry + p->geometry;
        int n = g->accessor;
        fprintf(f, "%s{\"primitives\":[{\"attributes\":{\"POSITION\":%d,\"NORMAL\":%d", i ? "," : "", n, n + 1);
        if (g->textured)
            fprintf(f, ",\"TEXCOORD_0\":%d", n + 2);
        fprintf(f, "},\"indices\":%d,\"material\":%d}]}", n + (g->textured ? 3 : 2), p->material);
    }
    fputs("],\"materials\":[", f);
    for (int i = 0; i < m->materials; i++) {
        if (i)
            fputc(',', f);
        gltf_material(f, m, i);
    }
    if (m->images) {
        fputs("],\"textures\":[", f);
        for (int i = 0; i < m->images; i++)
            fprintf(f, "%s{\"source\":%d}", i ? "," : "", i);
        fputs("],\"images\":[", f);
        for (int i = 0; i < m->images; i++)
            fprintf(f, "%s{\"bufferView\":%d,\"mimeType\":\"image/png\"}", i ? "," : "", 2 * m->unique + i);
    }
    fputs("],\"accessors\":[", f);
    for (int i = 0; i < m->unique; i++) {
        Geometry *g = m->geometry + i;
        int view = 2 * i;
        fprintf(f,
                "%s{\"bufferView\":%d,\"componentType\":5126,\"count\":%d,\"type\":\"VEC3\","
                "\"min\":[%.9g,%.9g,%.9g],\"max\":[%.9g,%.9g,%.9g]},"
                "{\"bufferView\":%d,\"byteOffset\":12,\"componentType\":5126,\"count\":%d,\"type\":\"VEC3\"},",
                i ? "," : "", view, g->n, g->lo[0], g->lo[1], g->lo[2], g->hi[0], g->hi[1], g->hi[2], view,
                g->n);
        if (g->textured)
            fprintf(
                f,
                "{\"bufferView\":%d,\"byteOffset\":24,\"componentType\":5126,\"count\":%d,\"type\":\"VEC2\"},",
                view, g->n);
        fprintf(f, "{\"bufferView\":%d,\"componentType\":5123,\"count\":%d,\"type\":\"SCALAR\"}", view + 1,
                g->indices);
    }
    fputs("],\"bufferViews\":[", f);
    for (int i = 0; i < m->unique; i++) {
        Geometry *g = m->geometry + i;
        int stride = g->textured ? 32 : 24, size = g->n * stride;
        fprintf(f,
                "%s{\"buffer\":0,\"byteOffset\":%d,\"byteLength\":%d,\"byteStride\":%d,\"target\":34962},"
                "{\"buffer\":0,\"byteOffset\":%d,\"byteLength\":%d,\"target\":34963}",
                i ? "," : "", g->offset, size, stride, g->offset + size, 2 * g->indices);
    }
    for (int i = 0; i < m->materials; i++) {
        Finish *mat = m->finishes + i;
        if (mat->image >= 0)
            fprintf(f, ",{\"buffer\":0,\"byteOffset\":%ld,\"byteLength\":%ld}", mat->start, mat->size);
    }
    fprintf(f, "],\"buffers\":[{\"byteLength\":%ld", bytes);
    if (!glb) {
        fputs(",\"uri\":\"data:application/octet-stream;base64,", f);
        if (!send_buffer(f, bin, true))
            return false;
        fputc('"', f);
    }
    fputs("}]}", f);
    if (glb) {
        if (!align_four(f, ' '))
            return false;
        long json = ftell(f) - 20;
        write32(f, (uint32_t)bytes);
        write32(f, 0x004e4942);
        if (!send_buffer(f, bin, false))
            return false;
        long end = ftell(f);
        if (fseek(f, 8, SEEK_SET))
            return false;
        write32(f, (uint32_t)end);
        write32(f, (uint32_t)json);
        if (fseek(f, 0, SEEK_END))
            return false;
    }
    return model_size_ok(f);
}

static void usd_material(FILE *f, Finish *mat, int id0) {
    fprintf(f,
            "def Material \"Mat%d\" {\n"
            " token outputs:surface.connect = </House/Looks/Mat%d/Surface.outputs:surface>\n"
            " def Shader \"Surface\" {\n"
            "  uniform token info:id = \"UsdPreviewSurface\"\n"
            "  float inputs:metallic = %.7g\n"
            "  float inputs:roughness = %.7g\n",
            id0, id0, mat->metal, mat->rough);
    if (mat->image < 0)
        fprintf(f, "  color3f inputs:diffuseColor = (%.8g,%.8g,%.8g)\n", linear(mat->rgb >> 16),
                linear(mat->rgb >> 8), linear(mat->rgb));
    else
        fprintf(f, "  color3f inputs:diffuseColor.connect = </House/Looks/Mat%d/Color.outputs:rgb>\n", id0);
    if (mat->alpha)
        fprintf(f, "  float inputs:opacity.connect = </House/Looks/Mat%d/Color.outputs:a>\n", id0);
    else if (mat->opacity < 1)
        fprintf(f, "  float inputs:opacity = %.7g\n", mat->opacity);
    if (mat->strength > 0)
        fprintf(f, "  color3f inputs:emissiveColor = (%.8g,%.8g,%.8g)\n",
                linear(mat->glow >> 16) * mat->strength, linear(mat->glow >> 8) * mat->strength,
                linear(mat->glow) * mat->strength);
    fputs("  token outputs:surface\n }\n", f);
    if (mat->image >= 0) {
        fprintf(f,
                " def Shader \"UV\" {\n"
                "  uniform token info:id = \"UsdPrimvarReader_float2\"\n"
                "  string inputs:varname = \"st\"\n"
                "  float2 outputs:result\n }\n"
                " def Shader \"Color\" {\n"
                "  uniform token info:id = \"UsdUVTexture\"\n"
                "  asset inputs:file = @textures/t%d.png@\n"
                "  token inputs:sourceColorSpace = \"sRGB\"\n"
                "  token inputs:wrapS = \"repeat\"\n"
                "  token inputs:wrapT = \"repeat\"\n"
                "  float2 inputs:st.connect = </House/Looks/Mat%d/UV.outputs:result>\n"
                "  float4 inputs:scale = (1,1,1,%.7g)\n"
                "  float3 outputs:rgb\n  float outputs:a\n }\n",
                mat->image, id0, mat->opacity);
    }
    fputs("}\n", f);
}
static bool usd_shape(FILE *f, Model *m, int index) {
    Geometry *g = m->geometry + index;
    Work *w = m->work;
    if (!read_geometry(m, index))
        return false;
    fputs(" uniform token subdivisionScheme = \"none\"\n uniform bool doubleSided = true\n"
          " int[] faceVertexCounts = [",
          f);
    for (int i = 0; i < g->indices; i += 3)
        fputs(i ? ",3" : "3", f);
    fputs("]\n int[] faceVertexIndices = [", f);
    for (int i = 0; i < g->indices; i++)
        fprintf(f, "%s%u", i ? "," : "", w->index[i]);
    for (int k = 0; k < 2; k++) {
        fputs(k ? "]\n normal3f[] normals = [" : "]\n point3f[] points = [", f);
        double s = k ? 1 : .0254;
        for (int i = 0; i < g->n; i++) {
            float *p = k ? w->v[i].n : w->v[i].xyz;
            fprintf(f, "%s(%.9g,%.9g,%.9g)", i ? "," : "", s * p[0], s * p[1], s * p[2]);
        }
    }
    fputs("] (interpolation = \"vertex\")\n", f);
    if (g->textured) {
        fputs(" texCoord2f[] primvars:st = [", f);
        for (int i = 0; i < g->n; i++) {
            float *t = w->v[i].uv;
            fprintf(f, "%s(%.9g,%.9g)", i ? "," : "", t[0], 1. - t[1]);
        }
        fputs("] (interpolation = \"vertex\")\n", f);
    }
    return model_size_ok(f);
}
static bool usd_model(FILE *f, Model *m) {
    fputs("#usda 1.0\n(\n defaultPrim = \"House\"\n metersPerUnit = 1\n upAxis = \"Y\"\n)\n"
          "def Xform \"House\" {\ndef Scope \"Looks\" {\n",
          f);
    for (int i = 0; i < m->materials; i++)
        usd_material(f, m->finishes + i, i);
    fputs("}\n", f);
    for (int i = 0; i < m->count; i++) {
        Piece *p = m->pieces + i;
        m->geometry[p->geometry].textured |= m->finishes[p->material].image >= 0;
    }
    for (int i = 0; i < m->count; i++) {
        Piece *p = m->pieces + i;
        Finish *mat = m->finishes + p->material;
        Geometry *g = m->geometry + p->geometry;
        V3 t = times(p->origin, .0254);
        fprintf(f,
                "def Xform \"Part%d\" (\n displayName = \"%s\"\n prepend apiSchemas = "
                "[\"MaterialBindingAPI\"]\n) {\n"
                " double3 xformOp:translate = (%.12g,%.12g,%.12g)\n"
                " uniform token[] xformOpOrder = [\"xformOp:translate\"]\n"
                " rel material:binding = </House/Looks/Mat%d>\n",
                i, p->group, t.x, t.y, t.z, p->material);
        if (g->first)
            fprintf(f, " def Mesh \"Shape\" (\n  prepend references = </House/Part%d/Shape>\n ) {\n",
                    g->first - 1);
        else {
            fputs(" def Mesh \"Shape\" {\n", f);
            if (!usd_shape(f, m, p->geometry))
                return false;
            g->first = i + 1;
        }
        fprintf(
            f, "  color3f[] primvars:displayColor = [(%.8g,%.8g,%.8g)] (interpolation = \"constant\")\n }\n}\n",
            linear(mat->rgb >> 16), linear(mat->rgb >> 8), linear(mat->rgb));
    }
    fputs("}\n", f);
    return model_size_ok(f);
}
static bool zip_model(FILE *f, Model *m, const char *stem) {
    Archive a = {0};
    FILE *file = scratch_stream();
    if (!file)
        return false;
    bool usd = m->cmd == USDZ_FILE, obj = m->cmd == OBJ_FILE;
    begin_archive(&a, f, m->images + 2);
    char main_name[256], mtl[256];
    format_utf8(main_name, sizeof main_name, "%.240s.%s", usd ? "House" : stem,
                usd   ? "usda"
                : obj ? "obj"
                      : "dae");
    format_utf8(mtl, sizeof mtl, "%.240s.mtl", stem);
    FILE *library = obj ? scratch_stream() : NULL;
    bool ok = usd ? usd_model(file, m) : obj ? library && export_obj(file, library, m, mtl) : collada(file, m);
    ok = ok && zip_file(&a, main_name, file, 0, ftell(file));
    if (library) {
        ok = ok && zip_file(&a, mtl, library, 0, ftell(library));
        fclose(library);
    }
    for (int i = 0; i < m->materials && ok; i++) {
        Finish *mat = m->finishes + i;
        if (mat->image < 0)
            continue;
        char name[64];
        snprintf(name, sizeof name, "textures/t%d.png", mat->image);
        ok = zip_file(&a, name, m->store, mat->start, mat->size);
    }
    fclose(file);
    return close_archive(&a, ok);
}

static const wchar_t *filename_part(const wchar_t *path) {
    const wchar_t *base = path;
    for (const wchar_t *p = path; *p; p++)
        if (*p == L'\\' || *p == L'/')
            base = p + 1;
    return base;
}
static bool companion_name(wchar_t out[32768], const wchar_t *path) {
    const wchar_t *extension = wcsrchr(filename_part(path), L'.');
    if (!extension || _wcsicmp(extension, L".obj") || wcslen(path) > 32730)
        return false;
    wcscpy(out, path);
    wcscpy(out + (extension - path), L".mtl");
    return true;
}
/* Publish the two Wavefront files together. If installing the second file
   fails, put the previous material file back before returning the error. */
static bool obj_pair(FILE *obj, const wchar_t *tmp, const wchar_t *path, Model *m) {
    typedef struct {
        wchar_t name[32768], stage[32768], previous[32768];
    } Pair;
    Pair *p = resize(NULL, sizeof *p);
    char leaf[1024];
    bool ok = companion_name(p->name, path) &&
              WideCharToMultiByte(CP_UTF8, 0, filename_part(p->name), -1, leaf, sizeof leaf, NULL, NULL) > 0;
    FILE *mtl = ok ? saving(p->name, p->stage) : NULL;
    bool created = mtl != NULL;
    if (mtl)
        ok = close_output(mtl, export_obj(obj, mtl, m, leaf));
    else
        ok = false;
    ok = close_output(obj, ok);
    bool backed = false, installed = false;
    if (ok && flag(m->options, "replaceMaterial") && GetFileAttributesW(p->name) != INVALID_FILE_ATTRIBUTES) {
        wcscpy(p->previous, p->stage);
        wcscpy(wcsrchr(p->previous, L'.'), L".old");
        ok = !(GetFileAttributesW(p->name) &
               (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_REPARSE_POINT)) &&
             MoveFileExW(p->name, p->previous, MOVEFILE_WRITE_THROUGH);
        backed = ok;
    }
    if (ok)
        installed = MoveFileExW(p->stage, p->name, MOVEFILE_WRITE_THROUGH) != FALSE;
    ok = installed && MoveFileExW(tmp, path, MOVEFILE_WRITE_THROUGH | MOVEFILE_REPLACE_EXISTING);
    if (!ok) {
        if (installed)
            DeleteFileW(p->name);
        else if (created)
            DeleteFileW(p->stage);
        if (backed)
            MoveFileExW(p->previous, p->name, MOVEFILE_WRITE_THROUGH);
        DeleteFileW(tmp);
    } else if (backed)
        DeleteFileW(p->previous);
    free(p);
    return ok;
}
static bool write_scene(FILE *f, Model *m, const wchar_t *path) {
    if (archive_model(m->options) || m->cmd == USDZ_FILE) {
        const wchar_t *base = filename_part(path), *ext = wcsrchr(base, L'.');
        char name[256];
        int n = WideCharToMultiByte(CP_UTF8, 0, base, ext ? (int)(ext - base) : (int)wcslen(base), name, 240,
                                    NULL, NULL);
        name[n] = 0;
        safe_token(name);
        return zip_model(f, m, n ? name : "House");
    }
    if (m->cmd == GLB_FILE || m->cmd == GLTF_FILE) {
        FILE *bin = scratch_stream();
        if (!bin)
            return false;
        bool ok = gltf_output(f, bin, m);
        fclose(bin);
        return ok;
    }
    if (m->cmd == DAE_FILE)
        return collada(f, m);
    if (m->cmd == OBJ_FILE)
        return export_obj(f, NULL, m, NULL);
    return flat_model(f, m);
}
bool save_model(const wchar_t *path, Json *options) {
    const ModelFormat *type = model_format(options);
    if (!type)
        return false;
    FileOutput out;
    FILE *f = begin_output(&out, path);
    if (!f)
        return false;
    Model m = {
        .options = options, .cmd = type->command, .work = calloc(1, sizeof(Work)), .store = scratch_stream()};
    if (m.work && m.store)
        build_model(&m);
    else
        m.fail = true;
    bool ok = false;
    const wchar_t *ext = wcsrchr(filename_part(path), L'.');
    if (!m.fail && m.cmd == OBJ_FILE && !archive_model(options) && ext && !_wcsicmp(ext, L".obj")) {
        ok = obj_pair(f, out.temp, path, &m);
        free(out.temp);
    } else
        ok = end_output(&out, !m.fail && write_scene(f, &m, path));
    free_model(&m);
    return ok;
}

typedef struct {
    Json *base;
    ModelBounds box;
    unsigned mask;
    bool valid;
} ModelDialog;
static void model_edit(HWND h, Json *edits, void *user) {
    ModelDialog *ui = user;
    Json *o = copy(ui->base);
    merge_fields(o, edits);
    unsigned mask = 32;
    const char *keys[] = {"terrain", "furniture", "roof", "visibleOnly", "currentFloorOnly"};
    for (int i = 0; i < COUNT(keys); i++)
        if (flag(o, keys[i]))
            mask |= 1u << i;
    if (mask != ui->mask) {
        ui->valid = model_bounds(o, &ui->box);
        ui->mask = mask;
    }
    bool dxf = is(o, "format", "dxf"), stl = is(o, "format", "stl"), obj = is(o, "format", "obj");
    enable_inspector_field(h, "units", obj || dxf || is(o, "format", "3ds"));
    enable_inspector_field(h, "scale", stl);
    enable_inspector_field(h, "zip", obj || is(o, "format", "dae"));
    enable_inspector_field(h, "dwg", dxf);
    enable_inspector_field(h, "dwgVersion", dxf && flag(o, "dwg"));
    wchar_t info[256];
    if (!ui->valid)
        wcscpy(info, L"No 3D geometry to export with these settings.");
    else {
        V3 size = plus(ui->box.hi, times(ui->box.lo, -1));
        if (stl) {
            V3 mm = times(size, model_scale(o));
            swprintf(info, COUNT(info), L"Print size   %.1f x %.1f x %.1f mm high", mm.x, mm.z, mm.y);
        } else {
            char l[64], w[64], z[64], data[256];
            plan_length(l, size.x, plan());
            plan_length(w, size.z, plan());
            plan_length(z, size.y, plan());
            snprintf(data, sizeof data, "%s x %s x %s high    %d triangles", l, w, z, ui->box.triangles);
            wide(info, COUNT(info), data);
        }
    }
    SetDlgItemTextW(h, 13, info);
    EnableWindow(GetDlgItem(h, IDOK), ui->valid);
    drop(o);
}
static bool choose_model_path(Json *o, const wchar_t *converter) {
    const ModelFormat *type = model_format(o);
    if (!type)
        return false;
    bool dwg = type->command == DXF3D_FILE && flag(o, "dwg"), zip = archive_model(o);
    if (dwg && !*converter) {
        notice(L"DWG requires ODA File Converter. Install it in Program Files or export a 3D DXF.");
        return true;
    }
    const wchar_t *ext = dwg ? L".dwg" : zip ? L".zip" : type->extension;
    const wchar_t *filter = dwg   ? L"AutoCAD drawing (*.dwg)\0*.dwg\0"
                            : zip ? L"Model and textures (*.zip)\0*.zip\0"
                                  : type->filter;
    wchar_t *path = file_buffer();
    export_filename(path, NULL, "3D", ext);
    bool ok = true;
    if (select_file(path, true, ext + 1, filter)) {
        bool write = true;
        if (!zip && type->command == OBJ_FILE) {
            wchar_t *mtl = file_buffer();
            ok = companion_name(mtl, path);
            if (ok && GetFileAttributesW(mtl) != INVALID_FILE_ATTRIBUTES) {
                wchar_t msg[1024];
                swprintf(msg, COUNT(msg), L"Replace the existing material file %.900ls as well?",
                         filename_part(mtl));
                write = native_prompt(app.main, msg, L"Export 3D Model",
                                      MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES;
                setbool(o, "replaceMaterial", write);
            }
            free(mtl);
        }
        if (ok && write) {
            HCURSOR before = SetCursor(LoadCursorW(NULL, IDC_WAIT));
            ok = dwg ? save_dwg(converter, path, o) : save_model(path, o);
            SetCursor(before);
        }
    }
    free(path);
    return ok;
}
bool export_model(int command) {
    static char *saved;
    Json *o = saved ? parse(saved, strlen(saved)) : model_options(command);
    if (!o)
        return false;
    if (command != MODEL_EXPORT)
        for (int i = 0; i < COUNT(formats); i++)
            if (formats[i].command == command)
                setstr(o, "format", formats[i].name);
    wchar_t converter[MAX_PATH] = {0};
    if (!find_converter(converter))
        converter[0] = 0;
    const Setting fields[] = {
        {L"Format", "format", L"Model format", CHOICE, 0, 0, 0,
         "glb=Binary glTF (.glb)|gltf=glTF with embedded textures (.gltf)|dae=COLLADA (.dae)|obj=Wavefront OBJ "
         "+ MTL|"
         "3ds=3D Studio (.3ds)|dxf=AutoCAD 3D DWG/DXF|stl=STL for 3D printing|usdz=USDZ for AR Quick Look"},
        {L"Format", "units", L"OBJ, 3DS and CAD units", CHOICE, 0, 0, 0,
         "m=Meters|cm=Centimeters|mm=Millimeters|in=Inches|ft=Feet"},
        {L"Format", "scale", L"STL print scale", CHOICE, 0, 0, 0,
         "1=Full size (1:1)|24=1:24|48=1:48|50=1:50|96=1:96|100=1:100|200=1:200"},
        {L"Format", "zip", L"ZIP with textures (OBJ, DAE)", CHECK_BOX, 1},
        {L"Format", "dwg", *converter ? L"Save as DWG (ODA)" : L"DWG (needs ODA)", CHECK_BOX},
        {L"Format", "dwgVersion", L"DWG version", CHOICE, 0, 0, 0,
         "ACAD2018=AutoCAD 2018|ACAD2013=AutoCAD 2013|ACAD2010=AutoCAD 2010|ACAD2007=AutoCAD "
         "2007|ACAD2004=AutoCAD 2004|ACAD2000=AutoCAD 2000"},
        {L"Format", "_zip", L"Without ZIP", READ_FIELD, 0, 0, 0, "OBJ + MTL or DAE, colors only."},
        {L"Include", "terrain", L"Terrain, site and plants", CHECK_BOX, 1},
        {L"Include", "furniture", L"Furniture, fixtures, cabinets", CHECK_BOX, 1},
        {L"Include", "roof", L"Roof", CHECK_BOX, 1},
        {L"Include", "visibleOnly", L"Visible 3D layers only", CHECK_BOX, 1},
        {L"Include", "currentFloorOnly", L"Current floor only", CHECK_BOX},
        {L"Include", "_floor", L"Current floor", READ_FIELD, 0, 0, 0, text(floor_data(), "name")}};
    ModelDialog state = {.base = o};
    Inspector ui = {L"Export 3D Model", o, fields, COUNT(fields), app.main};
    ui.context = &state;
    ui.on_edit = model_edit;
    bool ok = true;
    if (inspect_settings(&ui) && state.valid) {
        free(saved);
        saved = encode(o);
        ok = choose_model_path(o, converter);
    }
    drop(o);
    return ok;
}
