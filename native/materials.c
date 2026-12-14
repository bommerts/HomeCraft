#include "desktop.h"
#include <ctype.h>
#include <wctype.h>

#define MAX_MATERIALS 2048
#define MAX_TEXTURES 256
#define MAX_TEXTURE_BYTES (16u * 1024u * 1024u)
#define MATERIAL_CLASSES                                                                                       \
    "general=General Material|matte=Matte|plastic=Plastic|polished=Polished|mirror=Mirror|metal=Shiny "        \
    "Metal|translucent=Translucent|transparent=Transparent|water=Water"
#define PATTERNS                                                                                               \
    "none=No pattern|lines=Parallel lines|crosshatch=Crosshatch|grid=Grid|grid-offset=Offset "                 \
    "grid|grid-step=Step "                                                                                     \
    "grid|brick=Brick|tile=Tile|shingles=Shingles|siding=Siding|herringbone=Herringbone|stone=Stone|concrete=" \
    "Concrete|sand=Sand"

static bool allowed(const char *options, const char *key) {
    if (!*key)
        return false;
    size_t n = strlen(key);
    for (const char *x = options; x && *x;) {
        if (!strncmp(x, key, n) && (x[n] == '=' || x[n] == '|' || !x[n]))
            return true;
        x = strchr(x, '|');
        if (x)
            x++;
    }
    return false;
}
static V read_pair(Json *o, const char *key, V fallback) {
    Json *pair = get(o, key);
    if (!pair || pair->kind != ARRAY || count(pair) != 2 || at(pair, 0)->kind != NUMBER ||
        at(pair, 1)->kind != NUMBER)
        return fallback;
    return v(at(pair, 0)->number, at(pair, 1)->number);
}
static void pair_value(Json *o, const char *key, V value) {
    Json *a = put(o, key, node(ARRAY));
    push_number(a, value.x);
    push_number(a, value.y);
}
static void number_range(Json *o, const char *key, double lo, double hi, double fallback) {
    setnum(o, key, clamp(number(o, key, fallback), lo, hi));
}
static void clean_pair(Json *m, const char *key, double lo, double hi) {
    if (!get(m, key))
        return;
    V x = read_pair(m, key, v(NAN, NAN));
    if (!isfinite(x.x + x.y))
        unset(m, key);
    else
        pair_value(m, key, v(clamp(x.x, lo, hi), clamp(x.y, lo, hi)));
}
static void sanitize_material(Json *m) {
    if (!*text(m, "name") || !text(m, "name")[strspn(text(m, "name"), " \t\n\r")])
        setstr(m, "name", "Custom Material");
    if (!valid_color(text(m, "color")))
        setstr(m, "color", "#c8c4bc");
    const char *colors[] = {"accent", "tint", "emissive"};
    for (int i = 0; i < COUNT(colors); i++)
        if (get(m, colors[i]) && !valid_color(text(m, colors[i])))
            setstr(m, colors[i], i == 1 ? "#ffffff" : text(m, "color"));
    number_range(m, "roughness", 0, 1, .8);
    number_range(m, "metalness", 0, 1, 0);
    number_range(m, "opacity", .02, 1, 1);
    if (get(m, "glow"))
        number_range(m, "glow", 0, 100, 0);
    if (get(m, "angle"))
        number_range(m, "angle", -360, 360, 0);
    if (get(m, "bump"))
        number_range(m, "bump", 0, 10, 0);
    if (get(m, "transmission"))
        number_range(m, "transmission", 0, 1, 0);
    if (!allowed(MATERIAL_CLASSES, text(m, "materialClass")))
        unset(m, "materialClass");
    clean_pair(m, "tile", .1, 1e5);
    clean_pair(m, "offset", -1e5, 1e5);
    Json *pat = get(m, "pattern");
    if (!allowed(PATTERNS, text(pat, "type")))
        unset(m, "pattern");
    else {
        number_range(pat, "width", .05, 10000, 12);
        number_range(pat, "height", .05, 10000, 12);
        if (get(pat, "angle"))
            number_range(pat, "angle", -360, 360, 0);
        if (get(pat, "rowOffset"))
            number_range(pat, "rowOffset", 0, 1, .5);
        if (get(pat, "shading"))
            number_range(pat, "shading", 0, 100, 50);
        if (get(pat, "lineWeight"))
            number_range(pat, "lineWeight", .25, 20, 1);
        if (!valid_color(text(pat, "lineColor")))
            unset(pat, "lineColor");
        clean_pair(pat, "offset", -1e5, 1e5);
    }
}
void normalize_materials(Json *p) {
    Json *list = get(p, "customMaterials");
    if (list && list->kind != ARRAY) {
        unset(p, "customMaterials");
        return;
    }
    for (int i = count(list) - 1; i >= 0; i--) {
        Json *m = at(list, i);
        if (!*id(m) || find_id(list, id(m)) != m) {
            remove_at(list, i);
            continue;
        }
        sanitize_material(m);
    }
}
Json *material_def(Library lib, Json *p, const char *name) {
    if (!name || !*name)
        return NULL;
    Json *m = find_id(get(p, "customMaterials"), name);
    return m ? m : get(get(lib.data, "materials"), name);
}
Json *catalog_material(Json *p, const char *name) {
    Json *def = material_def(app.lib, p, name);
    return def ? def : name ? find_id(get(app.catalog, "customMaterials"), name) : NULL;
}
uint32_t rgb_times(uint32_t rgb, uint32_t tint) {
    uint32_t out = 0;
    for (int i = 0; i < 24; i += 8)
        out |= ((((rgb >> i) & 255) * ((tint >> i) & 255) + 127) / 255) << i;
    return out;
}
static uint32_t base_color(Json *m, uint32_t fallback) {
    uint32_t rgb = color(text(m, "color"), fallback);
    return *text(m, "texture") ? rgb_times(rgb, color(text(m, "tint"), 0xffffff)) : rgb;
}
uint32_t plan_color(Library lib, Json *p, const char *name, uint32_t fallback) {
    return base_color(material_def(lib, p, name), fallback);
}
static Json *generator(const char *name) {
    return get(get(app.lib.data, "generators"), name);
}
void material_properties(MaterialMap *map, Json *p, Json *def) {
    (void)p;
    Json *g = generator(text(def, "texture"));
    *map = (MaterialMap){.def = def,
                         .color = base_color(def, 0xc8c4bc),
                         .tint = color(text(def, "tint"), 0xffffff),
                         .rough = clamp(number(def, "roughness", .85), 0, 1),
                         .metal = clamp(num(def, "metalness"), 0, 1),
                         .opacity = clamp(number(def, "opacity", 1), .02, 1),
                         .glow = clamp(number(def, "glow", num(def, "emissiveIntensity")), 0, 100),
                         .bump = clamp(num(def, "bump"), 0, 10),
                         .angle = clamp(num(def, "angle"), -360, 360) * PI / 180,
                         .transmission = clamp(num(def, "transmission"), 0, 1),
                         .tile = read_pair(def, "tile", read_pair(g, "tile", v(48, 48))),
                         .offset = read_pair(def, "offset", v(0, 0))};
    map->tile.x = clamp(map->tile.x, .1, 1e5);
    map->tile.y = clamp(map->tile.y, .1, 1e5);
    map->light = color(text(def, "emissive"), map->color);
    map->flame = is(def, "texture", "fx-flame");
    const char *kind = text(def, "materialClass");
    if (!*kind || SAME(kind, "general"))
        return;
    bool metal = SAME(kind, "metal"), mirror = SAME(kind, "mirror"), water = SAME(kind, "water"),
         glass = SAME(kind, "transparent");
    map->metal = metal || mirror ? 1 : 0;
    if (!glass && !water && !SAME(kind, "translucent"))
        map->opacity = 1;
    if (!glass && !SAME(kind, "translucent"))
        map->glow = 0;
    if (!glass && !water)
        map->transmission = 0;
    if (mirror)
        map->rough = .02;
    else if (SAME(kind, "matte"))
        map->rough = fmax(map->rough, .6);
    else if (SAME(kind, "polished"))
        map->rough = .12;
    else if (water || glass) {
        map->rough = water ? .06 : .04;
        map->opacity = fmin(map->opacity, water ? .90 : .95);
        map->transmission = clamp(number(def, "transmission", water ? .6 : .9), 0, 1);
    }
}
void free_material_map(MaterialMap *map) {
    free(map->pixels);
    free(map->relief);
    *map = (MaterialMap){0};
}
void free_material_book(MaterialBook *book) {
    for (int i = 0; i < book->n; i++)
        free_material_map(book->maps + i);
    free(book->maps);
    free(book->refs);
    *book = (MaterialBook){0};
}
static int map_index(MaterialBook *book, Json *p, Json *def, Json *owner) {
    if (!def)
        return -1;
    bool shade = is(def, "id", "furn-lampshade");
    double glow = 0, brightness = 1;
    if (shade && interior_lights(p, app.view) && light_state(p, owner, &brightness))
        glow = .9 * brightness;
    for (int i = 0; i < book->n; i++)
        if (book->maps[i].def == def && (!shade || fabs(book->maps[i].glow - glow) < 1e-6))
            return i;
    if (book->n >= MAX_MATERIALS) {
        book->limited = true;
        return -1;
    }
    if (book->n == book->cap) {
        book->cap = book->cap ? 2 * book->cap : 32;
        book->maps = resize(book->maps, (size_t)book->cap * sizeof(MaterialMap));
    }
    material_properties(&book->maps[book->n], p, def);
    if (shade)
        book->maps[book->n].glow = glow;
    return book->n++;
}

static int adjacent(Stretch e, bool left) {
    return left ? e.left : e.right;
}
int side_room(const Faces *faces, Json *wall, bool left, V position) {
    double d = INFINITY;
    int room = -1;
    for (int i = 0; faces && i < faces->edges; i++) {
        Stretch e = faces->edge[i];
        if (e.wall != wall)
            continue;
        double t = dist(closest(position, e.a, e.b), position);
        if (t < d) {
            d = t;
            room = adjacent(e, left);
        }
    }
    return room;
}
bool shared_side(const Faces *faces, Json *wall, bool left) {
    int first = -2;
    for (int i = 0; faces && i < faces->edges; i++)
        if (faces->edge[i].wall == wall) {
            int r = adjacent(faces->edge[i], left);
            if (first != -2 && first != r)
                return true;
            first = r;
        }
    return false;
}
bool face_slot(const Faces *faces, Json *wall, bool left, int room, char slot[128]) {
    const char *side = left ? "left" : "right";
    strcpy(slot, side);
    if (!shared_side(faces, wall, left))
        return true;
    const char *name = room >= 0 && room < faces->n ? id(faces->room[room].tag) : "outside";
    if (!*name || strlen(name) > 118)
        return false;
    snprintf(slot, 128, "%s@%s", side, name);
    return true;
}
const char *exterior_finish(Library lib, Json *p, const Faces *faces) {
    for (int i = 0; faces && i < faces->edges; i++) {
        Stretch e = faces->edge[i];
        if ((e.left < 0) == (e.right < 0) || dist(e.a, e.b) < 1)
            continue;
        char slot[128];
        face_slot(faces, e.wall, e.left < 0, -1, slot);
        const char *name = surface_override(p, e.wall, slot);
        if (!*name)
            name = surface_default(lib, p, e.wall, slot);
        if (*name)
            return name;
    }
    return "paint-white";
}
const char *surface_default(Library lib, Json *p, Json *o, const char *slot) {
    if (o && o == get(p, "foundation"))
        return SAME(slot, "beam") || SAME(slot, "post") ? "wood-oak" : "concrete";
    if (SAME(slot, "face") && get(o, "wallId") && get(o, "s0"))
        return "stone-ledgestone";
    if (SAME(slot, "floor")) {
        if (is_platform(p, o))
            return SAME(room_function(lib, p, o), "deck") ? "decking-cedar" : "concrete-broom";
        return is(o, "type", "garage") ? "concrete" : "floor-oak";
    }
    if (SAME(slot, "ceiling"))
        return "paint-ceiling";
    if (!o)
        return "";
    if ((SAME(slot, "pipe") || SAME(slot, "duct")) && run_info(o)) {
        Json *m = run_material(o);
        const char *key = text(get(m, "matByKind"), text(o, "kind"));
        return *key ? key : text(m, "mat");
    }
    if (!strncmp(slot, "molding", 7)) {
        const char *m = text(o, "material");
        if (!*m)
            m = text(get(settings(p), "moldings"), "material");
        return *m ? m : "trim-white";
    }
    if (get(o, "wallId") && get(o, "offset") &&
        (is(o, "kind", "door") || is(o, "kind", "window") || is(o, "kind", "opening"))) {
        const char *base = opening_material(lib, p, o, slot);
        if (*base)
            return base;
    }
    if (cabinet_type(o))
        return cabinet_material(p, o, slot);
    if (SAME(slot, "countertop") || SAME(slot, "backsplash"))
        return *text(o, "material") ? text(o, "material") : cabinet_material(p, o, slot);
    if (SAME(slot, "cap") && get(o, "pony")) {
        Json *type = find_id(get(p, "wallTypes"), text(get(o, "pony"), "lowerTypeId"));
        const char *face = text(at(get(type, "layers"), 0), "material");
        return !strncmp(face, "stone", 5) || SAME(face, "flagstone") || !strncmp(face, "brick", 5) ||
                       !strncmp(face, "block", 5) || !strncmp(face, "concrete", 8)
                   ? "concrete"
                   : "trim-white";
    }
    if (get(o, "catalogId")) {
        const char *base = text(get(definition(lib, o), "slots"), slot);
        if (*base)
            return base;
    }
    if (!strncmp(slot, "left", 4) || !strncmp(slot, "right", 5) || !strncmp(slot, "lower-", 6)) {
        bool pony = !strncmp(slot, "lower-", 6), left = (pony ? slot + 6 : slot)[0] == 'l';
        const char *type = pony ? text(get(o, "pony"), "lowerTypeId") : text(o, "typeId");
        Json *layers = get(find_id(get(p, "wallTypes"), type), "layers");
        Json *layer = at(layers, left != flag(o, "reverseLayers") ? 0 : count(layers) - 1);
        if (*text(layer, "material"))
            return is(layer, "material", "drywall") ? "paint-white" : text(layer, "material");
        if (is(o, "kind", "foundation") || is(o, "kind", "slab-footing"))
            return "concrete";
        return is(o, "typeId", "glass-wall") ? "glass-clear" : "paint-white";
    }
    if (SAME(slot, "railing") || SAME(slot, "balusters")) {
        const char *style =
            is(o, "kind", "deck-railing") ? text(get(o, "deckRail"), "style") : text(o, "railingStyle");
        return SAME(slot, "balusters") && SAME(style, "metal") ? "metal-black" : deck_rail_material(o, style);
    }
    if (SAME(slot, "rail"))
        return "wood-oak";
    if (SAME(slot, "stringer") && is(o, "type", "ramp"))
        return "concrete";
    if (SAME(slot, "tread") || SAME(slot, "treads"))
        return is(o, "type", "ramp") ? "concrete" : "wood-oak";
    if (SAME(slot, "panel"))
        return is(o, "railStyle", "glass") ? "glass-clear" : "paint-white";
    if (SAME(slot, "runner"))
        return "carpet-gray";
    if (SAME(slot, "baluster") || SAME(slot, "newel")) {
        if (is(o, "type", "spiral"))
            return "metal-black";
        if (SAME(slot, "baluster") && is(o, "railStyle", "cable"))
            return "metal-stainless";
        if (*text(o, "railingMaterial"))
            return text(o, "railingMaterial");
        return "trim-white";
    }
    if (SAME(slot, "framing") || SAME(slot, "sill"))
        return "lumber-spf";
    if (SAME(slot, "leaf"))
        return "door-white";
    if (SAME(slot, "hardware"))
        return "metal-brushed";
    if (get(o, "planeId") && get(o, "center")) {
        if (SAME(slot, "frame"))
            return "window-frame-bronze";
        if (SAME(slot, "glass"))
            return "glass-tinted";
    }
    if (SAME(slot, "glass"))
        return "glass-clear";
    if (SAME(slot, "frame") || SAME(slot, "casing") || SAME(slot, "trim") || SAME(slot, "riser") ||
        SAME(slot, "risers") || SAME(slot, "stringer"))
        return "trim-white";
    if (SAME(slot, "walls"))
        return "paint-white";
    if (SAME(slot, "soffit"))
        return text(settings(p), "roofSoffitMaterial");
    if (SAME(slot, "gutter"))
        return text(settings(p), "roofGutterMaterial");
    if (SAME(slot, "fascia"))
        return text(settings(p), "roofFasciaMaterial");
    if (SAME(slot, "shaft"))
        return text(settings(p), "roofCeilingMaterial");
    if (SAME(slot, "surface") || SAME(slot, "decking") || SAME(slot, "body")) {
        if (*text(o, "material"))
            return text(o, "material");
        if (SAME(slot, "decking") || (is(o, "kind", "patio") && get(o, "pts")))
            return deck_base_material(o);
        if (!get(o, "outline") && (get(o, "thickness") || get(o, "top")))
            return "concrete";
    }
    return get(get(lib.data, "materials"), slot) ? slot : "";
}
bool assign_surface(Json *p, Json *owner, const char *slot, const char *name) {
    char key[768];
    if (!*id(owner) || !slot || !*slot)
        return false;
    int n = snprintf(key, sizeof key, "%s:%s", id(owner), slot);
    if (n <= 0 || n >= COUNT(key))
        return false;
    if (name && *name) {
        Json *mats = ensure(p, "materials", OBJECT);
        if (!mats)
            return false;
        setstr(mats, key, name);
    } else
        unset(get(p, "materials"), key);
    return true;
}
const char *surface_override(Json *p, Json *owner, const char *slot) {
    if (!owner && SAME(slot, "ground"))
        return text(get(p, "materials"), "ground");
    if (!*id(owner))
        return "";
    char key[768];
    int n = snprintf(key, sizeof key, "%s:%s", id(owner), slot);
    if (n < 0 || n >= COUNT(key))
        return "";
    const char *name = text(get(p, "materials"), key);
    if (!*name && owner == get(p, "terrain") && SAME(slot, "surface"))
        name = text(get(p, "materials"), "terrain:terrain");
    if (!*name && SAME(slot, "duct") && run_info(owner))
        return surface_override(p, owner, "pipe");
    const char *at0 = strchr(slot, '@');
    if (!*name && at0) {
        key[(size_t)n - strlen(at0)] = 0;
        name = text(get(p, "materials"), key);
    }
    return name;
}
uint32_t surface_finish(Scene *s, Json *o, const char *slot, const char *base, uint32_t fallback) {
    if (s->proxy)
        o = s->proxy;
    const char *name = surface_override(s->plan, o, slot);
    if (!*name && base && *base)
        name = base;
    if (s->book && (fallback & SURFACE_CODE) && SURFACE_INDEX(fallback) < s->book->count) {
        FinishRef *ref = s->book->refs + SURFACE_INDEX(fallback);
        if (!*name && ref->map >= 0)
            name = id(s->book->maps[ref->map].def);
        fallback = ref->rgb;
    }
    if (!*name)
        name = surface_default(s->lib, s->plan, o, slot);
    Json *def = material_def(s->lib, s->plan, name);
    uint32_t rgb = base_color(def, fallback);
    MaterialBook *book = s->book;
    if (!book || (!*id(o) && s->room < 0 && !SAME(slot, "ground")))
        return rgb;
    if (book->count >= 65536) {
        book->limited = true;
        return rgb;
    }
    int index = map_index(book, s->plan, def, o);
    for (int i = book->count - 1; i >= 0 && i >= book->count - 24; i--) {
        FinishRef *r = book->refs + i;
        if (r->owner == o && r->room == s->room && r->level == s->level && r->map == index && r->rgb == rgb &&
            r->molding == s->molding && SAME(r->slot, slot))
            return SURFACE_CODE | (uint32_t)i;
    }
    if (book->capacity == book->count) {
        book->capacity = book->capacity ? book->capacity * 2 : 128;
        book->refs = resize(book->refs, (size_t)book->capacity * sizeof(FinishRef));
    }
    FinishRef *ref = book->refs + book->count;
    *ref = (FinishRef){
        .owner = o, .level = s->level, .room = s->room, .map = index, .rgb = rgb, .molding = s->molding};
    snprintf(ref->slot, sizeof ref->slot, "%s", slot);
    return SURFACE_CODE | (uint32_t)book->count++;
}
static void fresh_id(Json *m, const char *prefix) {
    Json *temp = node(OBJECT), *t = create(temp, "materials", NULL);
    char key[128];
    snprintf(key, sizeof key, "%s:%s", prefix, id(t));
    setstr(m, "id", key);
    drop(temp);
}
Json *material_draft(Json *source, bool keep_id) {
    Json *m = source ? copy(source) : node(OBJECT);
    if (!source) {
        setstr(m, "name", "Custom Material");
        setstr(m, "color", "#c8c4bc");
    } else {
        Json *g = generator(text(source, "texture")), *params = get(source, "textureParams");
        const char *accent = text(g, "accent");
        const char *main_color = text(params, text(g, "primary"));
        if (source == get(get(app.lib.data, "materials"), id(source)) && valid_color(main_color))
            setstr(m, "color", main_color);
        if (!get(m, "accent") && *accent && valid_color(text(params, accent)))
            setstr(m, "accent", text(params, accent));
        if (!get(m, "glow") && get(m, "emissiveIntensity"))
            setnum(m, "glow", num(m, "emissiveIntensity"));
        if (!keep_id) {
            char name[4096];
            wchar_t base[1024];
            wide_label(base, COUNT(base) - 7, text(m, "name"));
            wcscat(base, L" (copy)");
            if (WideCharToMultiByte(CP_UTF8, 0, base, -1, name, sizeof name, NULL, NULL))
                setstr(m, "name", name);
            unset(m, "category");
            setstr(m, "basedOn", id(source));
        }
    }
    if (!keep_id || !*id(m))
        fresh_id(m, "custom");
    sanitize_material(m);
    return m;
}
Json *save_material(Json *p, Json *draft) {
    if (!draft || !*id(draft))
        return NULL;
    Json *list = ensure(p, "customMaterials", ARRAY);
    if (!list)
        return NULL;
    Json *m = copy(draft);
    sanitize_material(m);
    EACH (list, i)
        if (is(at(list, i), "id", id(m))) {
            drop(at(list, i));
            list->child[i] = m;
            return m;
        }
    if (count(list) >= MAX_MATERIALS) {
        drop(m);
        return NULL;
    }
    return push(list, m);
}
Json *blend_material(Json *p, Json *base, Json *paint) {
    if (!base || !*text(base, "texture") || !paint || *text(paint, "texture"))
        return NULL;
    const char *mark = "--PAINTED: ";
    if (strstr(text(base, "name"), mark)) {
        Json *original = catalog_material(p, text(base, "basedOn"));
        if (original)
            base = original;
    }
    char name[540];
    snprintf(name, sizeof name, "%s%s%s", text(base, "name"), mark, text(paint, "name"));
    Json *list = get(p, "customMaterials");
    EACH (list, i) {
        Json *m = at(list, i);
        if (is(m, "basedOn", id(base)) && is(m, "name", name) &&
            !_stricmp(text(m, "tint"), text(paint, "color")))
            return m;
    }
    Json *m = material_draft(base, false);
    setstr(m, "name", name);
    setstr(m, "category", "Blended");
    setstr(m, "tint", text(paint, "color"));
    Json *result = save_material(p, m);
    drop(m);
    return result;
}
static size_t texture_bytes(Json *p) {
    Json *items = get(p, "textures");
    size_t size = 0;
    EACH (items, i)
        size += strlen(text(at(items, i), "dataUrl"));
    return size;
}
static bool copy_texture(Json *p, Json *picture) {
    if (!picture || !*id(picture))
        return false;
    Json *items = ensure(p, "textures", ARRAY), *present = find_id(items, id(picture));
    if (present)
        return is(present, "dataUrl", text(picture, "dataUrl"));
    if (!items || count(items) >= MAX_TEXTURES ||
        texture_bytes(p) + strlen(text(picture, "dataUrl")) > MAX_TEXTURE_BYTES)
        return false;
    Json *image0 = copy(picture);
    free(image0->key);
    image0->key = NULL;
    push(items, image0);
    return true;
}
// Each finish has its own repeat dimensions. Identical image bytes need
// only one texture entry, even when imported or filed under a second name.
static Json *reuse_texture(Json *data, Json *material, Json *photo) {
    const char *url = text(photo, "dataUrl");
    if (!*url)
        return photo;
    Json *images = get(data, "textures");
    EACH (images, i) {
        Json *old = at(images, i);
        if (old == photo)
            return old;
        if (!*id(old) || strlen(id(old)) > 240 || !is(old, "dataUrl", url))
            continue;
        char key[256];
        snprintf(key, sizeof key, "asset:%s", id(old));
        setstr(material, "texture", key);
        return old;
    }
    return photo;
}
static bool drawing_uses(Json *p, const char *key) {
    Json *defs = get(p, "cadBlockDefs");
    for (int i = -1; i < count(defs); i++) {
        Json *shapes = i < 0 ? get(p, "cadShapes") : get(at(defs, i), "shapes");
        EACH (shapes, j)
            if (is(at(shapes, j), "imageId", key))
                return true;
    }
    return false;
}
// The same photo can appear both as a tracing overlay and on one or more finishes.
Json *transfer_texture(Json *dest, Json *source, bool external) {
    Json *items = get(dest, "textures"), *same = find_id(items, id(source));
    if (same && (!external || is(same, "dataUrl", text(source, "dataUrl"))))
        return same;
    if (external && *text(source, "dataUrl")) {
        EACH (items, i) {
            Json *old = at(items, i);
            if (*id(old) && strlen(id(old)) <= 240 && is(old, "dataUrl", text(source, "dataUrl")))
                return old;
        }
    }
    if (same) {
        Json *image = copy(source);
        do {
            fresh_id(image, "img");
        } while (find_id(items, id(image)));
        bool ok = copy_texture(dest, image);
        drop(image);
        return ok ? at(items, count(items) - 1) : NULL;
    }
    return copy_texture(dest, source) ? find_id(get(dest, "textures"), id(source)) : NULL;
}
int discard_textures(Json *p, bool erase0) {
    Json *textures = get(p, "textures"), *list = get(p, "customMaterials"), *bindings = get(p, "materials");
    int count0 = 0;
    for (int i = count(textures) - 1; i >= 0; i--) {
        const char *key = id(at(textures, i));
        bool used = false;
        EACH (list, j) {
            const char *texture = text(at(list, j), "texture");
            if (!strncmp(texture, "asset:", 6) && SAME(texture + 6, key)) {
                used = true;
                break;
            }
        }
        EACH (bindings, j) {
            const char *m = str(at(bindings, j));
            if (!strncmp(m, "asset:", 6) && SAME(m + 6, key)) {
                used = true;
                break;
            }
        }
        if (!used && !drawing_uses(p, key)) {
            count0++;
            if (erase0)
                remove_at(textures, i);
        }
    }
    return count0;
}
bool catalog_install(Json *p, Json *m) {
    if (!m)
        return false;
    if (strncmp(id(m), "user:", 5) || find_id(get(p, "customMaterials"), id(m)))
        return true;
    Json *list = get(p, "customMaterials");
    if ((list && list->kind != ARRAY) || count(list) >= MAX_MATERIALS)
        return false;
    const char *name = text(m, "texture");
    if (!strncmp(name, "asset:", 6) && !copy_texture(p, find_id(get(app.catalog, "textures"), name + 6)))
        return false;
    return save_material(p, m) != NULL;
}

// Specifications can select a catalog material without using the painter. Keep
// its definition and image in the same undo step as the first such assignment.
static bool adopt_fields(Json *p, Json *parent, bool finish_group) {
    EACH (parent, i) {
        Json *part = at(parent, i);
        const char *name = part->key ? part->key : "";
        if (part->kind == ARRAY || part->kind == OBJECT) {
            if (parent == p && (SAME(name, "customMaterials") || SAME(name, "textures")))
                continue;
            if (!adopt_fields(p, part, SAME(name, "materials") || SAME(name, "mat")))
                return false;
        } else if (part->kind == STRING && !strncmp(str(part), "user:", 5)) {
            if (!finish_group && !strstr(name, "Material") && !allowed("material|finish|ceiling|floor", name))
                continue;
            if (find_id(get(p, "customMaterials"), str(part)))
                continue;
            Json *m = find_id(get(app.catalog, "customMaterials"), str(part));
            if (m && !catalog_install(p, m))
                return false;
        }
    }
    return true;
}
bool adopt_finishes(Json *p) {
    return !count(get(app.catalog, "customMaterials")) || adopt_fields(p, p, false);
}
static bool equivalent_finish(Json *a, Json *b, bool root) {
    if (!a || !b || a->kind != b->kind)
        return a == b;
    if (a->kind == STRING)
        return SAME(str(a), str(b));
    if (a->kind == NUMBER || a->kind == J_BOOL)
        return a->number == b->number;
    if (a->kind == ARRAY) {
        if (count(a) != count(b))
            return false;
        EACH (a, i)
            if (!equivalent_finish(at(a, i), at(b, i), false))
                return false;
    }
    if (a->kind == OBJECT) {
        for (int k = 0; k < 2; k++) {
            Json *x = k ? b : a, *y = k ? a : b;
            EACH (x, i) {
                Json *part = at(x, i);
                if (root && allowed("id|category|basedOn", part->key))
                    continue;
                Json *other = get(y, part->key);
                if (!other || (!k && !equivalent_finish(part, other, false)))
                    return false;
            }
        }
    }
    return true;
}
Json *transfer_finish(Json *dest, Json *draft, bool external) {
    Json *list = get(dest, "customMaterials"), *same = find_id(list, id(draft));
    if (same && (!external || equivalent_finish(same, draft, true)))
        return same;
    if (same) {
        EACH (list, i)
            if (equivalent_finish(at(list, i), draft, true))
                return at(list, i);
        do {
            fresh_id(draft, "custom");
        } while (find_id(list, id(draft)));
    }
    return save_material(dest, draft);
}
static bool take_finish(Json *dest, Json *p, Json *m, const char *folder, Json *pending) {
    if (!m || !dest)
        return false;
    Json *list = get(dest, "customMaterials");
    Json *draft = material_draft(m, true);
    const char *name = text(draft, "texture");
    bool asset = !strncmp(name, "asset:", 6);
    Json *image0 = NULL;
    if (asset) {
        image0 = pending ? pending : find_id(get(p, "textures"), name + 6);
        if (!image0)
            image0 = find_id(get(app.catalog, "textures"), name + 6);
        image0 = reuse_texture(dest, draft, image0);
    }
    EACH (list, i) {
        Json *old = at(list, i);
        if (equivalent_finish(old, draft, true)) {
            drop(draft);
            return true;
        }
    }
    if (count(list) >= MAX_MATERIALS || (list && list->kind != ARRAY)) {
        drop(draft);
        return false;
    }
    const char *base = *text(m, "basedOn") ? text(m, "basedOn") : id(m);
    setstr(draft, "basedOn", base);
    setstr(draft, "category", folder);
    fresh_id(draft, "user");
    bool ok = !asset || copy_texture(dest, image0);
    if (ok)
        ok = save_material(dest, draft) != NULL;
    drop(draft);
    return ok;
}
bool catalog_take(Json *p, Json *m, const char *folder) {
    return take_finish(app.catalog, p, m, folder, NULL);
}
static Json *texture_options(Json *draft) {
    Json *rows = node(ARRAY);
    setstr(list_row(rows, "Solid color", NULL), "id", "");
    Json *items = get(app.lib.data, "generators");
    EACH (items, i) {
        Json *g = at(items, i);
        setstr(list_row(rows, text(g, "label"), NULL), "id", id(g));
    }
    Json *sources[] = {get(plan(), "textures"), get(app.catalog, "textures")};
    for (int j = 0; j < COUNT(sources); j++)
        EACH (sources[j], i) {
            Json *asset = at(sources[j], i);
            char key[256];
            snprintf(key, sizeof key, "asset:%s", id(asset));
            if (!find_id(rows, key) && (j == 0 || is(draft, "texture", key)))
                setstr(list_row(rows, text(asset, "name"), NULL), "id", key);
        }
    const char *texture = text(draft, "texture");
    if (*texture && !find_id(rows, texture))
        setstr(list_row(rows, text(draft, "name"), NULL), "id", texture);
    return rows;
}
static void apply_colors(Json *m) {
    Json *g = generator(text(m, "texture"));
    if (!g)
        return;
    Json *par = ensure(m, "textureParams", OBJECT);
    if (!par)
        par = put(m, "textureParams", node(OBJECT));
    setstr(par, text(g, "primary"), text(m, "color"));
    if (*text(g, "accent") && valid_color(text(m, "accent")))
        setstr(par, text(g, "accent"), text(m, "accent"));
}
static bool pattern_height(Json *p) {
    return allowed("grid|grid-offset|grid-step|brick|tile|shingles|herringbone", text(p, "type"));
}
static V finish_size(V x, double min, double max) {
    return v(clamp(round(x.x * 1000) / 1000, min, max), clamp(round(x.y * 1000) / 1000, min, max));
}
static void change_pattern_type(Json *p) {
    const char *k = text(p, "type");
    V size = v(12, 12);
    unset(p, "rowOffset");
    if (allowed("lines|crosshatch|siding|concrete", k))
        size = v(6, 6);
    else if (allowed("grid-offset|grid-step", k)) {
        size.y = 6;
        setnum(p, "rowOffset", .25);
    } else if (SAME(k, "brick"))
        size = v(8, 2.667);
    else if (SAME(k, "shingles"))
        size.y = 5;
    else if (SAME(k, "herringbone"))
        size.y = 3;
    else if (SAME(k, "sand"))
        size = v(3, 3);
    setnum(p, "width", size.x);
    setnum(p, "height", size.y);
}
static void change_class(Json *m) {
    const char *c = text(m, "materialClass");
    if (num(m, "opacity") > .8 && allowed("transparent|water", c))
        setnum(m, "opacity", SAME(c, "water") ? .7 : .3);
    if (num(m, "opacity") > .95 && SAME(c, "translucent"))
        setnum(m, "opacity", .75);
    if (num(m, "roughness") > .6 && allowed("plastic|metal", c))
        setnum(m, "roughness", SAME(c, "plastic") ? .4 : .3);
}
static void init_texture(Json *m, Json *edit) {
    Json *g = generator(text(m, "texture")), *params = get(g, "defaults");
    unset(m, "textureParams");
    if (!*text(m, "texture")) {
        const char *clear[] = {"texture", "tile", "offset", "angle", "bump", "tint"};
        for (int i = 0; i < COUNT(clear); i++)
            unset(m, clear[i]);
        setbool(edit, "blend", false);
        return;
    }
    if (g) {
        put(m, "textureParams", params ? copy(params) : node(OBJECT));
        if (!flag(edit, "touched") && valid_color(text(params, text(g, "primary"))))
            setstr(m, "color", text(params, text(g, "primary")));
        if (!*text(m, "accent") && valid_color(text(params, text(g, "accent"))))
            setstr(m, "accent", text(params, text(g, "accent")));
        setnum(m, "bump", num(g, "bump"));
        pair_value(m, "tile", read_pair(g, "tile", v(48, 48)));
    } else if (!strncmp(text(m, "texture"), "asset:", 6)) {
        const char *id0 = text(m, "texture") + 6;
        Json *image0 = get(edit, "photo");
        if (!is(image0, "id", id0))
            image0 = find_id(get(plan(), "textures"), id0);
        if (!image0)
            image0 = find_id(get(app.catalog, "textures"), id0);
        if (image0)
            pair_value(m, "tile", v(number(image0, "width", 48), number(image0, "height", 48)));
        if (!get(m, "tint"))
            setstr(m, "tint", "#ffffff");
    }
}
static void update_finish_fields(Json *m) {
    Json *edit = get(m, "_edit"), *pat = material_pattern(m);
    V tile = read_pair(m, "tile", read_pair(generator(text(m, "texture")), "tile", v(48, 48)));
    V offset0 = read_pair(m, "offset", v(0, 0)), shift = read_pair(pat, "offset", v(0, 0));
    setnum(edit, "width", tile.x);
    setnum(edit, "height", tile.y);
    setnum(edit, "x", offset0.x);
    setnum(edit, "y", offset0.y);
    setnum(edit, "patternX", shift.x);
    setnum(edit, "patternY", shift.y);
    setbool(edit, "automatic", !get(m, "pattern"));
    put(edit, "pattern", pat);
}
static void place_finish(Json *m, V pos, double angle) {
    if (pos.x || pos.y)
        pair_value(m, "offset", pos);
    else
        unset(m, "offset");
    angle = fmod(fmod(angle, 360) + 360, 360);
    if (angle)
        setnum(m, "angle", angle);
    else
        unset(m, "angle");
}
// Apply one control change to the isolated dialog copy. All dependent values are
// updated together, so switching pages, previewing and accepting see the same data.
void change_finish(Json *m, const char *key, Json *value) {
    Json *edit = get(m, "_edit"), *pat = get(edit, "pattern");
    V tile = v(num(edit, "width"), num(edit, "height")), size = v(num(pat, "width"), num(pat, "height"));
    V offset0 = v(num(edit, "x"), num(edit, "y")), origin = v(num(edit, "patternX"), num(edit, "patternY"));
    double angle = num(m, "angle"), turn = num(pat, "angle");
    bool sync = flag(m, "patternSync") && *text(m, "texture");
    bool type = SAME(key, "_edit.pattern.type") && !is(pat, "type", str(value));
    assign_property(m, key, value);
    if (SAME(key, "texture"))
        init_texture(m, edit);
    if (SAME(key, "materialClass"))
        change_class(m);
    if (SAME(key, "color"))
        setbool(edit, "touched", true);
    if (SAME(key, "tint"))
        setbool(edit, "blend", true);
    if (SAME(key, "_edit.blend")) {
        if (flag(edit, "blend") || !strncmp(text(m, "texture"), "asset:", 6))
            setstr(m, "tint", "#ffffff");
        else
            unset(m, "tint");
    }
    if (SAME(key, "_edit.useImage") && flag(edit, "useImage") && valid_color(text(m, "imageColor")))
        setstr(m, "color", text(m, "imageColor"));
    if (SAME(key, "_edit.automatic")) {
        if (flag(edit, "automatic"))
            unset(m, "pattern");
        else
            put(m, "pattern", copy(pat));
    } else if (!strncmp(key, "_edit.pattern", 13)) {
        if (type)
            change_pattern_type(pat);
        if (SAME(key, "_edit.pattern.width") || SAME(key, "_edit.pattern.height")) {
            bool x = SAME(key, "_edit.pattern.width");
            V cur = v(num(pat, "width"), num(pat, "height"));
            if (!pattern_height(pat))
                cur.x = cur.y = x ? cur.x : cur.y;
            else if (flag(edit, "retainPattern"))
                cur = mul(size, x ? cur.x / fmax(.05, size.x) : cur.y / fmax(.05, size.y));
            cur = finish_size(cur, .05, 1e4);
            setnum(pat, "width", cur.x);
            setnum(pat, "height", cur.y);
            if (sync)
                pair_value(
                    m, "tile",
                    finish_size(v(tile.x * cur.x / fmax(.05, size.x), tile.y * cur.y / fmax(.05, size.y)), .1,
                                1e5));
        }
        V next = v(num(edit, "patternX"), num(edit, "patternY"));
        double next_turn = num(pat, "angle");
        if (sync && (dist(next, origin) > 0 || next_turn != turn))
            place_finish(m, add(offset0, sub(next, origin)), angle + next_turn - turn);
        place_finish(pat, next, next_turn);
        put(m, "pattern", copy(pat));
    } else if (SAME(key, "_edit.width") || SAME(key, "_edit.height")) {
        V next = v(num(edit, "width"), num(edit, "height"));
        if (flag(edit, "retain"))
            next = mul(tile, SAME(key, "_edit.width") ? next.x / fmax(.1, tile.x) : next.y / fmax(.1, tile.y));
        next = finish_size(next, .1, 1e5);
        pair_value(m, "tile", next);
        if (sync && get(m, "pattern")) {
            double sx = next.x / fmax(tile.x, .1), sy = pattern_height(pat) ? next.y / fmax(tile.y, .1) : sx;
            V shape = finish_size(v(size.x * sx, size.y * sy), .05, 1e4);
            setnum(get(m, "pattern"), "width", shape.x);
            setnum(get(m, "pattern"), "height", shape.y);
        }
    } else if (SAME(key, "angle") || SAME(key, "_edit.x") || SAME(key, "_edit.y")) {
        V next = v(num(edit, "x"), num(edit, "y"));
        double next_angle = num(m, "angle");
        if (sync && get(m, "pattern"))
            place_finish(get(m, "pattern"), add(origin, sub(next, offset0)), turn + next_angle - angle);
        place_finish(m, next, next_angle);
    }
    if (SAME(key, "texture") || SAME(key, "color") || SAME(key, "accent"))
        apply_colors(m);
    sanitize_material(m);
    update_finish_fields(m);
}

// Defaults mirror the selected generator. Leave absent parameters absent until
// a control is edited, including values inherited from a catalog finish.
int texture_fields(Json *work, Setting *fields) {
    const char *key = text(work, "texture");
    int seed = generator_seed(key), n = 0;
    if (!seed)
        return 0;
    fields[n++] = (Setting){L"Texture details", "textureParams.seed", L"Variation seed", INTEGER, seed, 1, 1e7};
#define DETAIL(ids, key0, caption, ...)                                                                        \
    {                                                                                                          \
        ids, {                                                                                                 \
            L"Texture details", "textureParams." #key0, L##caption, __VA_ARGS__                                \
        }                                                                                                      \
    }
#define TILE_TYPES "tile-grid|checker|subway|hex-tile|penny-tile"
    static const struct {
        const char *kinds;
        Setting field;
    } params[] = {
        DETAIL("wood-grain", vertical, "Vertical grain", CHECK_BOX, 1),
        DETAIL("wood-planks", rows, "Plank rows", INTEGER, 16, 1, 512),
        DETAIL("wood-planks", boards, "Average boards per row", REAL_VALUE, 1.6, 0, 512),
        DETAIL("wood-planks", bevel, "Edge bevel", REAL_VALUE, 1.5, .01, 64),
        DETAIL("wood-grain", rings, "Grain rings", INTEGER, 34, 1, 1024),
        DETAIL("wood-planks", rings, "Grain rings", INTEGER, 64, 1, 1024),
        DETAIL("wood-grain", figure, "Grain variation", REAL_VALUE, 1.2, 0, 12),
        DETAIL("wood-planks", figure, "Grain variation", REAL_VALUE, 1.4, 0, 12),
        DETAIL("wood-grain", cathedral, "Grain arches", REAL_VALUE, 0, 0, 4),
        DETAIL("wood-planks", cathedral, "Grain arches", REAL_VALUE, .3, 0, 4),
        DETAIL("herringbone", chevron, "Chevron", CHECK_BOX),
        DETAIL("herringbone", ratio, "Length to width ratio", INTEGER, 4, 1, 32),
        DETAIL("herringbone", rings, "Grain rings", INTEGER, 60, 1, 1024),
        DETAIL("herringbone|checker", cols, "Columns", INTEGER, 2, 1, 512),
        DETAIL("brick|tile-grid|subway|slate|pavers", cols, "Columns", INTEGER, 4, 1, 512),
        DETAIL("barrel-tile", cols, "Columns", INTEGER, 6, 1, 512),
        DETAIL("herringbone|subway|shingles|slate|cedar-shake|pavers", rows, "Rows", INTEGER, 8, 1, 512),
        DETAIL("tile-grid", rows, "Rows", INTEGER, 4, 1, 512),
        DETAIL("checker", rows, "Rows", INTEGER, 2, 1, 512),
        DETAIL("barrel-tile", rows, "Rows", INTEGER, 5, 1, 512),
        DETAIL("brick", courses, "Courses", INTEGER, 12, 1, 512),
        DETAIL("brick", bond, "Brick bond", CHOICE, 0, 0, 0, "running=Running|stack=Stack"),
        DETAIL("brick", surface, "Surface", CHOICE, 0, 0, 0, "brick=Brick|cmu=Concrete block"),
        DETAIL("brick", painted, "Painted", CHECK_BOX),
        DETAIL("brick", flash, "Color flashes", REAL_VALUE, .25, 0, 1),
        DETAIL("brick|ashlar|" TILE_TYPES, color2, "Second color", HEX_COLOR, 0, 0, 0, "#3a3a3a"),
        DETAIL("wood-planks|herringbone|checker", joint, "Joint color", HEX_COLOR, 0, 0, 0, "#3b2a1d"),
        DETAIL("wood-planks|herringbone", jointWidth, "Joint size (pixels)", REAL_VALUE, 1.6, 0, 64),
        DETAIL("brick", jointWidth, "Joint size (pixels)", REAL_VALUE, 5, 0, 64),
        DETAIL("ashlar", jointWidth, "Joint size (pixels)", REAL_VALUE, 6, 0, 64),
        DETAIL("fieldstone", jointWidth, "Joint size (pixels)", REAL_VALUE, 9, 0, 64),
        DETAIL("ledgestone|subway|hex-tile|penny-tile", jointWidth, "Joint size (pixels)", REAL_VALUE, 3, 0,
               64),
        DETAIL("tile-grid", jointWidth, "Joint size (pixels)", REAL_VALUE, 4, 0, 64),
        DETAIL("checker", jointWidth, "Joint size (pixels)", REAL_VALUE, 2, 0, 64),
        DETAIL("pavers", jointWidth, "Joint size (pixels)", REAL_VALUE, 3.5, 0, 64),
        DETAIL("pavers", pattern, "Paver pattern", CHOICE, 0, 0, 0,
               "herringbone=Herringbone|basket=Basket weave|running=Running|random=Random|stack=Stack"),
        DETAIL("tile-grid|subway|checker", checker, "Alternate colors", CHECK_BOX),
        DETAIL("tile-grid|checker", offset, "Row offset (fraction)", REAL_VALUE, 0, 0, 1),
        DETAIL("subway", offset, "Row offset (fraction)", REAL_VALUE, .5, 0, 1),
        DETAIL("subway", bevel, "Edge bevel", REAL_VALUE, 4, .01, 64),
        DETAIL("tile-grid|checker", bevel, "Edge bevel", REAL_VALUE, 2, .01, 64),
        DETAIL("tile-grid|subway|checker", glaze, "Glazed edges", CHECK_BOX),
        DETAIL("penny-tile", pairs, "Column pairs", INTEGER, 8, 1, 512),
        DETAIL("hex-tile", pairs, "Column pairs", INTEGER, 4, 1, 512),
        DETAIL("penny-tile", size, "Diameter fraction", REAL_VALUE, .84, .05, 1),
        DETAIL(TILE_TYPES, mix, "Second color mix", REAL_VALUE, 0, 0, 1),
        DETAIL(TILE_TYPES, surface, "Tile finish", CHOICE, 0, 0, 0,
               "plain=Plain|glazed=Glazed|stone=Stone|travertine=Travertine|marble=Marble|slate=Slate|"
               "terracotta=Terracotta|concrete=Concrete|wood=Wood|zellige=Zellige"),
        DETAIL(TILE_TYPES, vein, "Vein or grain color", HEX_COLOR, 0, 0, 0, "#8c8c8a"),
        DETAIL(TILE_TYPES, rings, "Wood grain rings", INTEGER, 40, 1, 1024),
        DETAIL(TILE_TYPES "|marble", veins, "Marble veins", INTEGER, 2, 1, 512),
        DETAIL(TILE_TYPES "|marble", warp, "Vein variation", REAL_VALUE, 2.2, 0, 30),
        DETAIL(TILE_TYPES, sharp, "Vein sharpness", REAL_VALUE, 7, .01, 100),
        DETAIL("marble", sharp, "Vein sharpness", REAL_VALUE, 8, .01, 100),
        DETAIL("marble", secondary, "Fine veins", REAL_VALUE, .45, 0, 1),
        DETAIL("marble", cloud, "Clouding", REAL_VALUE, .06, 0, 1),
        DETAIL("marble", color3, "Accent veins", HEX_COLOR, 0, 0, 0, "#b49a6a"),
        DETAIL("ashlar", courses, "Courses", INTEGER, 6, 1, 512),
        DETAIL("ledgestone", courses, "Courses", INTEGER, 20, 1, 512),
        DETAIL("ashlar", heightVar, "Height variation", REAL_VALUE, .35, 0, .95),
        DETAIL("ashlar", widthVar, "Width variation", REAL_VALUE, .45, 0, .95),
        DETAIL("ashlar", aspect, "Stone width to height", REAL_VALUE, 2.2, .05, 50),
        DETAIL("ledgestone", aspect, "Stone width to height", REAL_VALUE, 7, .05, 50),
        DETAIL("ashlar|ledgestone", rough, "Roughness", REAL_VALUE, 1, 0, 4),
        DETAIL("ashlar|ledgestone", pillow, "Rounded edges", REAL_VALUE, .5, 0, 1),
        DETAIL("fieldstone", pillow, "Rounded edges", REAL_VALUE, .8, 0, 1),
        DETAIL("fieldstone", cells, "Stone count", INTEGER, 6, 1, 512),
        DETAIL("fieldstone", stretch, "Horizontal stretch", REAL_VALUE, 1.25, .1, 10),
        DETAIL("shingles", style, "Shingle style", CHOICE, 0, 0, 0,
               "architectural=Architectural|3tab=Three tab"),
        DETAIL("shingles", tabs, "Shingle tabs", INTEGER, 3, 1, 512),
        DETAIL("shingles", shadow, "Shadow", REAL_VALUE, .55, 0, 1),
        DETAIL("standing-seam", panels, "Panels", INTEGER, 3, 1, 512),
        DETAIL("standing-seam", ribs, "Ribs per panel", INTEGER, 0, 0, 512),
        DETAIL("standing-seam", seam, "Seam width", REAL_VALUE, 6, .1, 64),
        DETAIL("cedar-shake", weathered, "Weathering", REAL_VALUE, 0, 0, 1),
        DETAIL("cedar-shake", gap, "Gap", REAL_VALUE, 2.5, 0, 64),
        DETAIL("cedar-shake", aspect, "Shake width to height", REAL_VALUE, .85, .1, 10),
        DETAIL("lap-siding", profile, "Profile", CHOICE, 0, 0, 0, "lap=Lap|dutch=Dutch|vinyl=Vinyl"),
        DETAIL("lap-siding", boards, "Boards", INTEGER, 8, 1, 512),
        DETAIL("lap-siding", grain, "Wood grain", REAL_VALUE, .5, 0, 1),
        DETAIL("lap-siding", shadow, "Shadow", REAL_VALUE, .5, 0, 1),
        DETAIL("board-batten", battens, "Battens", INTEGER, 3, 1, 512),
        DETAIL("board-batten", width, "Batten width fraction", REAL_VALUE, .18, .01, 1),
        DETAIL("board-batten", grain, "Wood grain", REAL_VALUE, .3, 0, 1),
        DETAIL("stucco", cells, "Grain count", INTEGER, 22, 1, 512),
        DETAIL("stucco", roughness, "Roughness", REAL_VALUE, .6, 0, 1),
        DETAIL("log", rows, "Log courses", INTEGER, 6, 1, 512),
        DETAIL("log", chink, "Chinking fraction", REAL_VALUE, .1, 0, .9),
        DETAIL("concrete|broom", joints, "Slab joints", CHECK_BOX),
        DETAIL("concrete|broom", pits, "Pits", REAL_VALUE, .5, 0, 1),
        DETAIL("concrete", stain, "Staining", REAL_VALUE, .1, 0, 1),
        DETAIL("broom", stain, "Staining", REAL_VALUE, .07, 0, 1),
        DETAIL("concrete|broom", broom, "Broom finish", REAL_VALUE, 0, 0, 1),
        DETAIL("asphalt", density, "Aggregate density", REAL_VALUE, .3, 0, 1),
        DETAIL("gravel", cells, "Stone count", INTEGER, 60, 1, 512),
        DETAIL("mulch", cells, "Chip count", INTEGER, 36, 1, 512),
        DETAIL("soil", pebbles, "Pebbles", REAL_VALUE, .25, 0, 1),
        DETAIL("soil", grain, "Grain", REAL_VALUE, .14, 0, 1),
        DETAIL("soil", ripples, "Ripples", REAL_VALUE, 0, 0, 1),
        DETAIL("granite", cells, "Crystal count", INTEGER, 110, 1, 512),
        DETAIL("granite", flecks, "Flecks", REAL_VALUE, .45, 0, 1),
        DETAIL("granite", big, "Large crystals", REAL_VALUE, 0, 0, 1),
        DETAIL("terrazzo", cells, "Chip count", INTEGER, 44, 1, 512),
        DETAIL("terrazzo", density, "Chip density", REAL_VALUE, .5, 0, 1),
        DETAIL("terrazzo", big, "Large chips", REAL_VALUE, .18, 0, 1),
        DETAIL("speckle", density, "Speck density", REAL_VALUE, .25, 0, 1),
        DETAIL("speckle", cells, "Speck count", INTEGER, 150, 1, 512),
        DETAIL("speckle", cloud, "Clouding", REAL_VALUE, .04, 0, 1),
        DETAIL("carpet", pattern, "Carpet pattern", CHOICE, 0, 0, 0, "plain=Plain|berber=Berber"),
        DETAIL("carpet", pile, "Pile", REAL_VALUE, .14, 0, 1),
        DETAIL("fabric", threads, "Thread count", INTEGER, 96, 1, 512),
        DETAIL("fabric", weave, "Weave", CHOICE, 0, 0, 0, "plain=Plain|basket=Basket|twill=Twill"),
        DETAIL("fabric", slub, "Thread thickness variation", REAL_VALUE, .25, 0, 1),
        DETAIL("velvet", sheen, "Sheen", REAL_VALUE, .18, 0, 1),
        DETAIL("leather", cells, "Grain count", INTEGER, 64, 1, 512),
        DETAIL("leather", crease, "Creases", REAL_VALUE, .5, 0, 1),
        DETAIL("wallpaper-stripes", stripes, "Stripes", INTEGER, 6, 1, 512),
        DETAIL("wallpaper-stripes", ratio, "Stripe width fraction", REAL_VALUE, .5, 0, 1),
        DETAIL("wallpaper-stripes", pinstripe, "Pinstripes", CHECK_BOX),
        DETAIL("grasscloth", seams, "Seams", INTEGER, 1, 1, 512),
        DETAIL("brushed", streak, "Streaks", REAL_VALUE, .1, 0, 1),
        DETAIL("spangle", cells, "Flakes", INTEGER, 9, 1, 512),
        DETAIL("spangle", contrast, "Contrast", REAL_VALUE, .05, 0, 1),
        DETAIL("foliage", cells, "Leaves", INTEGER, 34, 1, 512),
        DETAIL("foliage", density, "Flower density", REAL_VALUE, .35, 0, 1),
        DETAIL("bark", style, "Bark style", CHOICE, 0, 0, 0, "furrowed=Furrowed|birch=Birch"),
        DETAIL("fiber", style, "Fiber type", CHOICE, 0, 0, 0, "batt=Batt|wrap=Wrap|paper=Paper"),
        DETAIL("wood-planks|herringbone|brick|fieldstone|slate|pavers", variation, "Color variation",
               REAL_VALUE, .12, 0, 1),
        DETAIL("shingles|barrel-tile|ashlar|ledgestone", variation, "Color variation", REAL_VALUE, .1, 0, 1),
        DETAIL("tile-grid|checker|subway|penny-tile", variation, "Color variation", REAL_VALUE, .04, 0, 1),
        DETAIL("hex-tile", variation, "Color variation", REAL_VALUE, .03, 0, 1),
        DETAIL("cedar-shake", variation, "Color variation", REAL_VALUE, .18, 0, 1),
        DETAIL("carpet", variation, "Color variation", REAL_VALUE, .06, 0, 1),
        DETAIL("fabric", variation, "Color variation", REAL_VALUE, .05, 0, 1)};
#undef TILE_TYPES
#undef DETAIL
    Json *par = get(work, "textureParams");
    for (int i = 0; i < COUNT(params) && n < MAX_TEXTURE_FIELDS; i++)
        if (allowed(params[i].kinds, key)) {
            Setting f = params[i].field;
            if (SAME(key, "checker") && SAME(f.path, "textureParams.color2"))
                continue;
            if (SAME(key, "checker") && SAME(f.path, "textureParams.checker"))
                f.initial = 1;
            if (SAME(key, "subway") && SAME(f.path, "textureParams.surface"))
                f.initial = 1;
            if (SAME(key, "broom") && SAME(f.path, "textureParams.broom"))
                f.initial = 1;
            if (SAME(key, "wood-planks")) {
                if (SAME(f.path, "textureParams.rows"))
                    f.initial = number(par, "planks", 16);
                if (SAME(f.path, "textureParams.rings"))
                    f.initial = number(par, "rows", number(par, "planks", 16)) * 4;
            }
            if (SAME(f.path, "textureParams.density") && SAME(key, "foliage") && !count(get(par, "flowers")))
                continue;
            fields[n++] = f;
        }
    return n;
}

// Keep one pending image in the dialog. Only the selected texture follows
// the material into the plan or the catalog when the user accepts.
typedef struct {
    Json *work, *textures, *data, **catalog;
    bool saved;
} FinishEdit;
static Json *finish_picture(Json *p, Json *m);
static bool commit_catalog(Json *next);
static Json *pending_picture(Json *work) {
    Json *asset = property(work, "_edit.photo");
    const char *key = text(work, "texture");
    if (!asset || strncmp(key, "asset:", 6) || !is(asset, "id", key + 6))
        return NULL;
    V tile = read_pair(work, "tile", v(48, 48));
    setnum(asset, "width", tile.x);
    setnum(asset, "height", tile.y);
    return asset;
}
static void texture_name(Json *image0) {
    wchar_t buf[1024];
    wide(buf, COUNT(buf), text(image0, "name"));
    wchar_t *ext = wcsrchr(buf, L'.');
    if (ext)
        *ext = 0;
    wchar_t *out = buf;
    for (wchar_t *s = buf; *s; s++) {
        bool separator = *s == L'_' || *s == L'-';
        if (separator && (out == buf || out[-1] == L' '))
            continue;
        *out++ = separator ? L' ' : *s;
    }
    *out = 0;
    wchar_t *start = buf;
    while (*start && iswspace(*start))
        start++;
    while (out > start && iswspace(out[-1]))
        *--out = 0;
    if (*start)
        CharUpperBuffW(start, 1);
    char name[4096];
    if (!*start || !WideCharToMultiByte(CP_UTF8, 0, start, -1, name, sizeof name, NULL, NULL))
        strcpy(name, "Imported Texture");
    setstr(image0, "name", name);
}
static bool browse_finish(FinishEdit *ctx) {
    wchar_t *path = select_path(false, L"png", picture_filter());
    if (!path)
        return false;
    Json *asset = node(OBJECT);
    uint32_t rgb;
    bool imported = import_picture(path, asset, 1024, &rgb);
    free(path);
    if (!imported) {
        drop(asset);
        notice(L"Could not read this image. Choose a supported image under 64 MiB and 100 megapixels.");
        return false;
    }
    texture_name(asset);
    fresh_id(asset, "tx");
    Json *work = ctx->work, *edit = get(work, "_edit"), *old = get(edit, "photo");
    Json *rows = ctx->textures;
    char key[256], hex[16];
    if (old) {
        snprintf(key, sizeof key, "asset:%s", id(old));
        for (int i = count(rows) - 1; i >= 0; i--)
            if (is(at(rows, i), "id", key))
                remove_at(rows, i);
    }
    snprintf(key, sizeof key, "asset:%s", id(asset));
    snprintf(hex, sizeof hex, "#%06x", rgb);
    const char *name = text(asset, "name");
    setstr(list_row(rows, name, NULL), "id", key);
    if (is(work, "name", "Custom Material") || is(work, "name", "New Material") ||
        (old && is(work, "name", text(old, "name"))))
        setstr(work, "name", name);
    put(edit, "photo", asset);
    setstr(work, "texture", key);
    unset(work, "textureParams");
    setstr(work, "color", hex);
    setstr(work, "imageColor", hex);
    if (!flag(edit, "blend") || !get(work, "tint"))
        setstr(work, "tint", "#ffffff");
    if (!get(work, "bump"))
        setnum(work, "bump", .3);
    V tile = v(48, clamp(round(4800 * num(asset, "height") / fmax(1, num(asset, "width"))) / 100, .1, 1e5));
    pair_value(work, "tile", tile);
    setnum(asset, "width", tile.x);
    setnum(asset, "height", tile.y);
    setbool(edit, "touched", true);
    update_finish_fields(work);
    return true;
}
static void clean_finish_draft(Json *work) {
    unset(work, "_edit");
    if (strncmp(text(work, "texture"), "asset:", 6))
        unset(work, "imageColor");
    trim_field(work, "name");
    trim_field(work, "category");
    sanitize_material(work);
}
static void finish_action(HWND h, Json *changes, void *context) {
    FinishEdit *e = context;
    if (flag(changes, "_browse")) {
        if (browse_finish(e))
            SetDlgItemTextW(h, 13, L"Choose OK to keep this image with the material.");
    } else if (flag(changes, "_library")) {
        Json *photo = pending_picture(e->work);
        Json *draft = copy(e->work);
        clean_finish_draft(draft);
        Json *next = copy(e->catalog && *e->catalog ? *e->catalog : app.catalog);
        int before = count(get(next, "customMaterials"));
        const char *folder = *text(draft, "category") ? text(draft, "category") : "My materials";
        bool ok = take_finish(next, e->data, draft, folder, photo);
        drop(draft);
        bool added = count(get(next, "customMaterials")) != before;
        if (ok && added) {
            if (e->catalog) {
                drop(*e->catalog);
                *e->catalog = next;
            } else {
                ok = commit_catalog(next);
                if (ok)
                    e->saved = true;
            }
            if (ok)
                next = NULL;
        }
        drop(next);
        SetDlgItemTextW(h, 13,
                        !ok          ? L"Could not save this material. Check the catalog folder and size limit."
                        : !added     ? L"This material is already in your User Catalog."
                        : e->catalog ? L"Click OK in Plan Materials to keep this catalog entry."
                                     : L"Added to the User Catalog.");
    }
}
static bool edit_finish(HWND owner, Json *draft, Json *data, bool user, bool importing, Json **catalog) {
    Json *textures = texture_options(draft), *work = copy(draft);
    Json *edit = put(work, "_edit", node(OBJECT));
    setbool(edit, "touched",
            !is(draft, "name", "Custom Material") || *text(draft, "basedOn") || !is(draft, "color", "#c8c4bc"));
    setbool(edit, "blend", *text(draft, "tint") && _stricmp(text(draft, "tint"), "#ffffff"));
    setbool(edit, "retain", true);
    setbool(edit, "retainPattern", true);
    update_finish_fields(work);
    FinishEdit context = {work, textures, data, catalog};
    if (importing && !browse_finish(&context)) {
        drop(work);
        drop(textures);
        return false;
    }
    const Setting f[] = {
        {L"General", "name", L"Name", LABEL},
        {L"General", "category", L"Category", LABEL},
        {L"General", "color", L"Main color", HEX_COLOR},
        {L"General", "accent", L"Accent or joint color", HEX_COLOR},
        {L"General", "_edit.blend", L"Blend with texture", CHECK_BOX},
        {L"General", "tint", L"Texture tint", HEX_COLOR, 0, 0, 0, "#ffffff"},
        {L"General", "materialClass", L"Material class", CHOICE, 0, 0, 0, MATERIAL_CLASSES},
        {L"General", "doubleSided", L"Show both sides", CHECK_BOX},
        {L"Texture", "texture", L"Texture", CHOICE, 0, 0, 0, NULL, textures},
        {L"Texture", "_edit.width", L"Repeat width", POSITIVE, 48, .1, 1e5},
        {L"Texture", "_edit.height", L"Repeat height", POSITIVE, 48, .1, 1e5},
        {L"Texture", "_edit.retain", L"Retain aspect ratio", CHECK_BOX, 1},
        {L"Texture", "patternSync", L"Sync pattern and texture", CHECK_BOX},
        {L"Texture", "_edit.x", L"Horizontal offset", DISTANCE, 0, -1e5, 1e5},
        {L"Texture", "_edit.y", L"Vertical offset", DISTANCE, 0, -1e5, 1e5},
        {L"Texture", "angle", L"Angle (degrees)", REAL_VALUE, 0, -360, 360},
        {L"Texture", "bump", L"Relief", REAL_VALUE, 0, 0, 10},

        {L"Finish", "roughness", L"Roughness", REAL_VALUE, .8, 0, 1},
        {L"Finish", "metalness", L"Metallic", REAL_VALUE, 0, 0, 1},
        {L"Finish", "opacity", L"Opacity", REAL_VALUE, 1, .02, 1},
        {L"Finish", "transmission", L"Light transmission", REAL_VALUE, 0, 0, 1},
        {L"Finish", "emissive", L"Emitted light color", HEX_COLOR},
        {L"Finish", "glow", L"Glow", REAL_VALUE, 0, 0, 100},
        {L"Pattern", "_edit.automatic", L"Follow texture layout", CHECK_BOX, 1},
        {L"Pattern", "_edit.pattern.type", L"Line pattern", CHOICE, 0, 0, 0, PATTERNS},
        {L"Pattern", "_edit.pattern.width", L"Width", POSITIVE, 12, .05, 1e4},
        {L"Pattern", "_edit.pattern.height", L"Height", POSITIVE, 12, .05, 1e4},
        {L"Pattern", "_edit.retainPattern", L"Retain aspect ratio", CHECK_BOX, 1},
        {L"Pattern", "_edit.pattern.rowOffset", L"Row offset (fraction)", REAL_VALUE, .5, 0, 1},
        {L"Pattern", "_edit.pattern.angle", L"Angle (degrees)", REAL_VALUE, 0, -360, 360},
        {L"Pattern", "_edit.patternX", L"Horizontal offset", DISTANCE, 0, -1e5, 1e5},
        {L"Pattern", "_edit.patternY", L"Vertical offset", DISTANCE, 0, -1e5, 1e5},
        {L"Pattern lines", "_edit.pattern.lineColor", L"Line color", HEX_COLOR, 0, 0, 0, "#000000"},
        {L"Pattern lines", "_edit.pattern.lineWeight", L"Line weight", REAL_VALUE, 1, .25, 20},
        {L"Pattern lines", "_edit.pattern.shading", L"Shading (%)", REAL_VALUE, 50, 0, 100},
        {L"Pattern lines", "patternSync", L"Sync pattern and texture", CHECK_BOX},
        {L"Image", "_browse", L"Texture image", ACTION_FIELD, 0, 0, 0, "Browse..."},
        {L"Image", "_edit.useImage", L"Restore image color", CHECK_BOX},
        {L"Image", "_library", L"User Catalog", ACTION_FIELD, 0, 0, 0, "Add to Library"}};

    Inspector ui = {.title = L"Define Material",
                    .target = work,
                    .fields = f,
                    .count = COUNT(f) - (user ? 1 : 0),
                    .owner = owner,
                    .material = true,
                    .image = finish_picture(data, draft),
                    .context = &context,
                    .on_edit = finish_action};
    bool ok = inspect_settings(&ui);
    if (context.saved)
        refresh();
    Json *photo = ok ? pending_picture(work) : NULL;
    if (photo) {
        Json *list = get(data, "customMaterials");
        if ((list && list->kind != ARRAY) || (!find_id(list, id(work)) && count(list) >= MAX_MATERIALS) ||
            !copy_texture(data, reuse_texture(data, work, photo))) {
            notice(
                L"Could not add this image. Check the 2,048 materials, 256 textures and 16 MiB image limits.");
            ok = false;
        }
    }
    if (ok) {
        clean_finish_draft(work);
        Json prev = *draft;
        *draft = *work;
        *work = prev;
    }
    drop(work);
    drop(textures);
    return ok;
}
bool define_material(Json *draft) {
    return edit_finish(NULL, draft, plan(), false, false, NULL);
}

typedef struct {
    char *key;
    Json *definition;
} MaterialUse;
static int compare_use(const void *a, const void *b) {
    const MaterialUse *x = a, *y = b;
    int c = strcmp(x->key, y->key);
    return c;
}
static Json *material_entry(Json *rows, Json *m) {
    Json *r = find_id(rows, id(m));
    if (!r) {
        r = list_row(rows, text(m, "name"), text(m, "category"));
        setstr(r, "id", id(m));
    }
    return r;
}
static int row_order(const void *a, const void *b) {
    return strcmp(id(*(Json *const *)a), id(*(Json *const *)b));
}
static int lookup_row(const void *key, const void *b) {
    return strcmp(key, id(*(Json *const *)b));
}
// Preserve saved finishes used by defaults and embedded component specifications,
// including objects that currently have no visible geometry.
static void direct_uses(Json *item, Json *rows) {
    if (*str(item)) {
        Json **r = bsearch(str(item), rows->child, (size_t)rows->n, sizeof(Json *), lookup_row);
        if (r && !flag(*r, "linked"))
            setbool(*r, "linked", true);
    } else
        EACH (item, i)
            direct_uses(at(item, i), rows);
}
static void usage_key(MaterialUse *u, const char *owner, const char *slot, Json *m) {
    size_t bytes = strlen(owner) + strlen(slot) + 2;
    u->key = resize(NULL, bytes);
    snprintf(u->key, bytes, "%s%s%s", owner, *slot ? ":" : "", slot);
    u->definition = m;
}
Json *used_materials(Json *p) {
    MaterialBook book = surface_index(p, NULL);
    Json *rows = node(ARRAY), *paint = get(p, "materials"), *list = get(p, "customMaterials");
    int n = 0;
    MaterialUse *items = resize(NULL, ((size_t)book.count + 1) * sizeof *items);
    for (int i = 0; i < book.count; i++) {
        FinishRef *r = book.refs + i;
        if (!r->used || r->map < 0 || SAME(r->slot, "ground"))
            continue;
        char room[96];
        const char *owner = id(r->owner);
        if (!*owner) {
            snprintf(room, sizeof room, "#room:%p:%d", (void *)r->level, r->room);
            owner = room;
        }
        if (strlen(owner) > 768) {
            book.limited = true;
            continue;
        }
        usage_key(items + n++, owner, r->slot, book.maps[r->map].def);
    }
    const char *ground = *text(paint, "ground") ? text(paint, "ground") : "ground-grass";
    Json *gm = material_def(app.lib, p, ground);
    if (gm) {
        usage_key(items + n++, "ground", "", gm);
    }
    qsort(items, (size_t)n, sizeof *items, compare_use);
    for (int i = 0; i < n; i++) {
        if (i && SAME(items[i - 1].key, items[i].key))
            continue;
        Json *entry = material_entry(rows, items[i].definition);
        setnum(entry, "uses", num(entry, "uses") + 1);
    }
    EACH (paint, i) {
        Json *item = at(paint, i), *m = material_def(app.lib, p, str(item));
        if (!m || !item->key)
            continue;
        Json *entry = material_entry(rows, m);
        setbool(entry, "assigned", true);
        MaterialUse key = {.key = item->key};
        MaterialUse *hit = bsearch(&key, items, (size_t)n, sizeof *items, compare_use);
        if (!hit)
            setnum(entry, "uses", num(entry, "uses") + 1);
    }
    for (int i = 0; i < n; i++)
        free(items[i].key);
    free(items);
    EACH (list, i) {
        Json *m = at(list, i);
        Json *entry = material_entry(rows, m);
        setbool(entry, "custom", true);
        if (book.limited)
            setbool(entry, "limited", true);
    }
    free_material_book(&book);
    if (count(rows)) {
        qsort(rows->child, (size_t)count(rows), sizeof(Json *), row_order);
        EACH (p, i) {
            Json *part = at(p, i);
            if (part != list && part != paint && !SAME(part->key, "textures"))
                direct_uses(part, rows);
        }
    }
    return rows;
}
static const char *plan_folder(char buf[1024]) {
    const wchar_t *name = app.path;
    for (const wchar_t *q = name; *q; q++)
        if (*q == L'\\' || *q == L'/')
            name = q + 1;
    if (!*name || !WideCharToMultiByte(CP_UTF8, 0, name, -1, buf, 1024, NULL, NULL))
        return "Untitled";
    char *ext = strrchr(buf, '.');
    if (ext)
        *ext = 0;
    return *buf ? buf : "Untitled";
}
static void save_to_catalog(Json *m, bool all) {
    Json *values = node(OBJECT);
    char folder[1024];
    setstr(values, "folder", all ? plan_folder(folder) : "My materials");
    const Setting f[] = {{L"Materials", "folder", L"Catalog folder", LABEL}};
    Inspector ui = {L"Add to User Catalog", values, f, COUNT(f)};
    if (inspect_settings(&ui)) {
        Json *backup = copy(app.catalog), *rows = all ? used_materials(plan()) : NULL;
        bool ok = true;
        if (all) {
            EACH (rows, i) {
                Json *row = at(rows, i), *source = material_def(app.lib, plan(), id(row));
                if (!source || (!num(row, "uses") && !flag(row, "assigned")))
                    continue;
                if (!catalog_take(plan(), source, text(values, "folder"))) {
                    ok = false;
                    break;
                }
            }
        } else
            ok = catalog_take(plan(), m, text(values, "folder"));
        if (!ok || !catalog_save()) {
            drop(app.catalog);
            app.catalog = backup;
            notice(L"Could not save these materials. Check the catalog location and 16 MiB limit.");
        } else
            drop(backup);
        drop(rows);
        refresh();
    }
    drop(values);
}
static Json *materials_for(Json *p) {
    Json *out = node(ARRAY);
    Json *sources[] = {get(p, "customMaterials"), get(app.catalog, "customMaterials"),
                       get(app.lib.data, "materials")};
    for (int k = 0; k < COUNT(sources); k++)
        EACH (sources[k], i) {
            Json *o = at(sources[k], i);
            if (k && find_id(sources[0], id(o)))
                continue;
            Json *r = list_row(out, text(o, "name"),
                               k == 0   ? "Plan materials"
                               : k == 1 ? "User catalog"
                                        : text(o, "category"));
            setstr(r, "id", id(o));
        }
    return out;
}
Json *material_list(void) {
    return materials_for(plan());
}
static int choose_replacement(HWND h, Json *p, Json *m) {
    Json *rows = materials_for(p);
    setstr(list_row(rows, "Default finish", "Remove matching overrides"), "id", "");
    int i = choose_item(h, L"Replace Material Throughout Plan", rows, 0, L"Replace"), n = 0;
    if (i >= 0) {
        const char *key = id(at(rows, i));
        Json *to = catalog_material(p, key);
        n = *key && !to ? -1 : replace_material(p, id(m), to);
    }
    drop(rows);
    return n;
}
static void edit_definition(Json *m, bool duplicate) {
    Json *draft = material_draft(m, !duplicate);
    // Saving from inside the editor can replace the catalog and its material pointers.
    Json *source = m && !strncmp(id(m), "user:", 5) ? copy(m) : NULL;
    if (define_material(draft)) {
        Json *result = NULL;
        if ((!source || catalog_install(plan(), source)) && (result = save_material(plan(), draft)) != NULL) {
            paint_activate(result);
            changed(true);
        } else
            changed(false);
    }
    drop(source);
    drop(draft);
}
void edit_paint_material(void) {
    Json *m = paint_current();
    if (m)
        edit_definition(m, !find_id(get(plan(), "customMaterials"), id(m)));
}
static void import_definition(void) {
    Json *m = material_draft(NULL, false);
    setstr(m, "category", "Imported");
    if (edit_finish(NULL, m, plan(), false, true, NULL)) {
        Json *result = save_material(plan(), m);
        if (result)
            paint_activate(result);
        changed(result != NULL);
    }
    drop(m);
}
bool material_command(int cmd) {
    if (cmd < MAT_PLAN || cmd > MAT_KEEP)
        return false;
    Json *m = paint_current();
    switch (cmd) {
    case MAT_NEW:
        edit_definition(NULL, false);
        break;
    case MAT_IMPORT:
        import_definition();
        break;
    case MAT_PLAN:
    case MAT_CATALOG:
        show_materials(cmd == MAT_CATALOG);
        break;
    case MAT_LIBRARY:
        save_to_catalog(NULL, true);
        break;
    case MAT_EDIT:
        start_variant(PAINT_TOOL, PAINT_EDIT, NULL);
        break;
    case MAT_KEEP:
    case MAT_REPLACE:
    case MAT_DUPLICATE:
        if (!m)
            notice(L"Select a material first.");
        else if (cmd == MAT_KEEP)
            save_to_catalog(m, false);
        else if (cmd == MAT_REPLACE) {
            int n = choose_replacement(NULL, plan(), m);
            if (n)
                changed(n > 0);
        } else
            edit_definition(m, true);
        break;
    case MAT_PURGE: {
        int n = discard_textures(plan(), false);
        if (!n)
            notice(L"No unused textures were found.");
        else {
            wchar_t msg[140];
            swprintf(msg, COUNT(msg), L"Remove %d unused texture image%ls from this plan?", n,
                     n > 1 ? L"s" : L"");
            if (native_prompt(app.main, msg, L"Plan Materials", MB_OKCANCEL | MB_ICONQUESTION) == IDOK) {
                discard_textures(plan(), true);
                changed(true);
            }
        }
        break;
    }
    default:
        return false;
    }
    return true;
}

typedef struct {
    Json *data, *catalog, *rows, *paint;
    DialogLayout layout;
    MaterialPane *pane;
    bool user, updating, dirty, descending;
    int sort;
} FinishManager;
static Json *managed_finish(FinishManager *e, const char *name) {
    return e->user ? find_id(get(e->data, "customMaterials"), name) : material_def(app.lib, e->data, name);
}
static const char *finish_origin(FinishManager *e, Json *row) {
    return e->user               ? "User Catalog"
           : flag(row, "custom") ? get(get(app.lib.data, "materials"), id(row)) ? "Edited library" : "Plan"
                                 : "Library";
}
static Json *row_item(HWND list, int index) {
    LVITEMW item = {.mask = LVIF_PARAM, .iItem = index};
    if (index < 0 || !ListView_GetItem(list, &item))
        return NULL;
    return (Json *)item.lParam;
}
static bool in_use(Json *row) {
    return num(row, "uses") > 0 || flag(row, "assigned") || flag(row, "linked") || flag(row, "limited");
}
static bool removable(FinishManager *e, Json *row) {
    return row && (e->user || (flag(row, "custom") && !in_use(row)));
}
static bool material_search(const wchar_t *name, const wchar_t *words) {
    const wchar_t *w = words;
    while (*w) {
        w += wcsspn(w, L" \t");
        int n = (int)wcscspn(w, L" \t");
        if (!n)
            break;
        if (FindNLSStringEx(LOCALE_NAME_USER_DEFAULT, FIND_FROMSTART | NORM_IGNORECASE, name, -1, w, n, NULL,
                            NULL, NULL, 0) < 0)
            return false;
        w += n;
    }
    return true;
}
static int CALLBACK sort_finishes(LPARAM a, LPARAM b, LPARAM state) {
    FinishManager *e = (FinishManager *)state;
    Json *x = (Json *)a, *y = (Json *)b;
    int c = e->sort == 1   ? (int)(num(x, "uses") - num(y, "uses"))
            : e->sort == 2 ? _stricmp(finish_origin(e, x), finish_origin(e, y))
            : e->sort == 3 ? _stricmp(text(x, "hint"), text(y, "hint"))
                           : 0;
    if (!c)
        c = _stricmp(text(x, "label"), text(y, "label"));
    if (!c)
        c = strcmp(id(x), id(y));
    return e->descending ? -c : c;
}
static Json *finish_picture(Json *p, Json *m) {
    const char *key = text(m, "texture");
    return !strncmp(key, "asset:", 6) ? find_id(get(p, "textures"), key + 6) : NULL;
}
static void manager_buttons(HWND h, FinishManager *e) {
    HWND list = GetDlgItem(h, 12);
    int first = ListView_GetNextItem(list, -1, LVNI_SELECTED);
    Json *row = row_item(list, first), *m = managed_finish(e, id(row));
    int n = (int)ListView_GetSelectedCount(list);
    bool one = n == 1 && m, erase0 = n > 0, merge = n > 1;
    for (int i = first; i >= 0; i = ListView_GetNextItem(list, i, LVNI_SELECTED)) {
        Json *item = row_item(list, i);
        if (!removable(e, item))
            erase0 = false;
        if (flag(item, "limited"))
            merge = false;
    }
    EnableWindow(GetDlgItem(h, 14), one);
    EnableWindow(GetDlgItem(h, 16), one);
    EnableWindow(GetDlgItem(h, 17), erase0);
    EnableWindow(GetDlgItem(h, 19), merge && !e->user);
    EnableWindow(GetDlgItem(h, 20), one && !e->user && !flag(row, "limited"));
    EnableWindow(GetDlgItem(h, 21), n > 0 && !e->user);
    EnableWindow(GetDlgItem(h, 22), one);
    EnableWindow(GetDlgItem(h, 23),
                 one && !e->user && flag(row, "custom") && get(get(app.lib.data, "materials"), id(row)));
    show_sample(e->pane, m, finish_picture(e->data, m));
    wchar_t details[512] = {0}, name[256], category[160];
    wide(name, COUNT(name), text(m, "name"));
    wide(category, COUNT(category), text(m, "category"));
    if (n > 1)
        swprintf(details, COUNT(details), L"%d selected. Merge keeps %.125ls.", n, name);
    else if (m)
        swprintf(details, COUNT(details), L"%.120ls\r\n%.96ls  %ls", name, category,
                 flag(row, "linked")    ? L"Used in settings"
                 : flag(row, "limited") ? L"Usage incomplete"
                                        : L"");
    SetDlgItemTextW(h, 13, details);
}
static void list_finishes(HWND h, FinishManager *e, const char *select, bool rebuild) {
    HWND list = GetDlgItem(h, 12);
    e->updating = true;
    ListView_DeleteAllItems(list);
    if (rebuild) {
        drop(e->rows);
        e->rows = e->user ? node(ARRAY) : used_materials(e->data);
        if (e->user) {
            Json *items = get(e->data, "customMaterials");
            EACH (items, i)
                material_entry(e->rows, at(items, i));
        }
    }
    int active = 0;
    wchar_t words[256], title[384], hint[256], source[64], line[700], uses[48];
    GetDlgItemTextW(h, 10, words, COUNT(words));
    bool purge = discard_textures(e->data, false) > 0;
    EACH (e->rows, i) {
        Json *row = at(e->rows, i);
        if (in_use(row))
            active++;
        if (removable(e, row))
            purge = true;
        wide_label(title, COUNT(title), text(row, "label"));
        wide_label(hint, COUNT(hint), text(row, "hint"));
        wide(source, COUNT(source), finish_origin(e, row));
        swprintf(line, COUNT(line), L"%ls %ls %ls", title, hint, source);
        if (!material_search(line, words))
            continue;
        LVITEMW item = {.mask = LVIF_TEXT | LVIF_PARAM,
                        .iItem = ListView_GetItemCount(list),
                        .pszText = title,
                        .lParam = (LPARAM)row};
        int j = ListView_InsertItem(list, &item);
        if (j < 0)
            continue;
        swprintf(uses, COUNT(uses), L"%d", (int)num(row, "uses"));
        if (!e->user)
            ListView_SetItemText(list, j, 1, uses);
        ListView_SetItemText(list, j, 2, source);
        ListView_SetItemText(list, j, 3, hint);
        if (select && is(row, "id", select))
            ListView_SetItemState(list, j, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    }
    ListView_SortItems(list, sort_finishes, (LPARAM)e);
    int j = ListView_GetNextItem(list, -1, LVNI_SELECTED);
    if (j < 0 && ListView_GetItemCount(list) > 0) {
        j = 0;
        ListView_SetItemState(list, j, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    }
    if (j >= 0)
        ListView_EnsureVisible(list, j, FALSE);
    if (e->user)
        swprintf(line, COUNT(line), L"%d materials", count(e->rows));
    else
        swprintf(line, COUNT(line), L"%d materials, %d in use", count(e->rows), active);
    SetDlgItemTextW(h, 11, line);
    EnableWindow(GetDlgItem(h, 18), purge && !e->user);
    e->updating = false;
    manager_buttons(h, e);
}

static bool manager_delete(FinishManager *e, Json *names, bool purge, bool restore) {
    Json *list = get(e->data, "customMaterials");
    bool changed_any = false;
    for (int i = count(list) - 1; i >= 0; i--) {
        Json *m = at(list, i), *row = find_id(e->rows, id(m));
        if (!purge && !get(names, id(m)))
            continue;
        if (restore ? !get(get(app.lib.data, "materials"), id(m)) : !removable(e, row))
            continue;
        remove_at(list, i);
        changed_any = true;
    }
    if (purge || e->user)
        changed_any |= discard_textures(e->data, true) > 0;
    return changed_any;
}
static bool manager_library(FinishManager *e, Json *names) {
    Json *next = copy(e->catalog ? e->catalog : app.catalog);
    bool ok = true;
    EACH (names, i) {
        Json *m = managed_finish(e, at(names, i)->key);
        if (!take_finish(next, e->data, m, *text(m, "category") ? text(m, "category") : "My materials", NULL)) {
            ok = false;
            break;
        }
    }
    if (ok) {
        drop(e->catalog);
        e->catalog = next;
    } else
        drop(next);
    return ok;
}
static Json *manager_edit(HWND h, FinishManager *e, Json *m, int cmd) {
    Json *draft = material_draft(m, cmd == 14);
    if (e->user && cmd != 14)
        fresh_id(draft, "user");
    if (!edit_finish(h, draft, e->data, e->user, false, e->user ? NULL : &e->catalog)) {
        drop(draft);
        return NULL;
    }
    bool ok = true;
    if (!strncmp(text(draft, "texture"), "asset:", 6) && !finish_picture(e->data, draft)) {
        Json *photo = finish_picture(e->user ? plan() : app.catalog, draft);
        ok = photo && copy_texture(e->data, photo);
    }
    Json *saved = ok ? save_material(e->data, draft) : NULL;
    if (!saved) {
        const wchar_t *error = L"Could not save the material. Check the image and material limits.";
        if (h == app.main)
            notice(error);
        else
            SetDlgItemTextW(h, 24, error);
    }
    drop(draft);
    return saved;
}
static void manager_action(HWND h, FinishManager *e, int cmd) {
    HWND list = GetDlgItem(h, 12);
    if (!IsWindowEnabled(GetDlgItem(h, cmd)))
        return;
    int first = ListView_GetNextItem(list, -1, LVNI_SELECTED);
    Json *row = row_item(list, first), *m = managed_finish(e, id(row));
    Json *names = node(OBJECT), *selection = string_value(id(row));
    for (int j = first; j >= 0; j = ListView_GetNextItem(list, j, LVNI_SELECTED))
        setbool(names, id(row_item(list, j)), true);
    bool dirty = false;
    if (cmd == 14 || cmd == 15 || cmd == 16) {
        Json *saved = manager_edit(h, e, cmd == 15 ? NULL : m, cmd);
        if (saved) {
            drop(selection);
            selection = string_value(id(saved));
            dirty = true;
        }
    } else if (cmd == 17 || cmd == 18 || cmd == 23)
        dirty = manager_delete(e, names, cmd == 18, cmd == 23);
    else if (cmd == 19 && m) {
        unset(names, id(m));
        int n = merge_finishes(e->data, names, m);
        if (n < 0)
            SetDlgItemTextW(h, 24, L"The plan exceeds the material or surface limit. Merge canceled.");
        else {
            Json *rows = e->rows;
            e->rows = used_materials(e->data);
            dirty = manager_delete(e, names, false, false) || n > 0;
            drop(e->rows);
            e->rows = rows;
        }
    } else if (cmd == 20 && m) {
        int n = choose_replacement(h, e->data, m);
        dirty = n > 0;
        if (n < 0)
            SetDlgItemTextW(h, 24,
                            L"The plan exceeds the material, image or surface limit. Replacement canceled.");
    } else if (cmd == 21)
        SetDlgItemTextW(h, 24,
                        manager_library(e, names)
                            ? L"Click OK to save the selected materials to the User Catalog."
                            : L"Could not add the selection. Check the User Catalog and its 16 MiB limit.");
    if (dirty) {
        e->dirty = true;
        e->updating = true;
        SetDlgItemTextW(h, 10, L"");
        e->updating = false;
        list_finishes(h, e, str(selection), true);
        SetDlgItemTextW(h, 24, L"Click OK to keep your changes or Cancel to discard them.");
    }
    drop(names);
    drop(selection);
}

static INT_PTR CALLBACK manager_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    FinishManager *e = (FinishManager *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        e = (FinishManager *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        e->updating = true;
        if (e->user) {
            SetWindowTextW(h, L"User Catalog Materials");
            int hide[] = {18, 19, 20, 21, 23};
            for (int j = 0; j < COUNT(hide); j++) {
                EnableWindow(GetDlgItem(h, hide[j]), FALSE);
                ShowWindow(GetDlgItem(h, hide[j]), SW_HIDE);
            }
            SetDlgItemTextW(h, 24, L"Edits to the User Catalog leave copies already saved in plans unchanged.");
        } else
            SetDlgItemTextW(h, 24,
                            L"Select several materials with Ctrl or Shift. Merge keeps the first one listed. "
                            L"Purge removes unused definitions and images.");
        e->pane = attach_sample(h, 402, 8, 196, 177);
        static const DialogAnchor anchors[] = {{10, GROW_X},
                                               {11, MOVE_X},
                                               {12, GROW_X | GROW_Y},
                                               {13, MOVE_X | MOVE_Y},
                                               {14, MOVE_Y},
                                               {15, MOVE_Y},
                                               {16, MOVE_Y},
                                               {17, MOVE_Y},
                                               {18, MOVE_Y},
                                               {19, MOVE_Y},
                                               {20, MOVE_Y},
                                               {21, MOVE_Y},
                                               {22, MOVE_Y},
                                               {23, MOVE_Y},
                                               {24, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y},
                                               {30, MOVE_X | GROW_Y},
                                               {31, MOVE_X},
                                               {32, MOVE_X},
                                               {33, MOVE_X | MOVE_Y},
                                               {34, MOVE_X | MOVE_Y},
                                               {35, MOVE_X | MOVE_Y}};
        init_dialog_layout(h, &e->layout, anchors, COUNT(anchors));
        SendDlgItemMessageW(h, 10, EM_SETLIMITTEXT, 255, 0);
        HWND list = GetDlgItem(h, 12);
        ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP |
                                                    LVS_EX_GRIDLINES);
        static const struct {
            wchar_t *label;
            int width;
        } cols[] = {{L"Material", 153}, {L"Uses", 38}, {L"Source", 73}, {L"Category", 109}};
        for (int j = 0; j < COUNT(cols); j++) {
            RECT r = {0, 0, cols[j].width, 0};
            if (e->user && j == 1)
                r.right = 0;
            if (e->user && j == 0)
                r.right += 38;
            MapDialogRect(h, &r);
            LVCOLUMNW c = {.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                           .pszText = cols[j].label,
                           .cx = r.right,
                           .fmt = j == 1 ? LVCFMT_RIGHT : LVCFMT_LEFT};
            ListView_InsertColumn(list, j, &c);
        }
        list_finishes(h, e, id(paint_current()), true);
        return TRUE;
    }
    if (!e)
        return FALSE;
    if (size_dialog(h, &e->layout, msg, wp, lp))
        return TRUE;
    if (e->updating)
        return FALSE;
    HWND list = GetDlgItem(h, 12);
    if (msg == WM_NOTIFY && ((NMHDR *)lp)->idFrom == 12) {
        NMHDR *header = (NMHDR *)lp;
        if (header->code == LVN_ITEMCHANGED)
            manager_buttons(h, e);
        else if (header->code == NM_DBLCLK)
            manager_action(h, e, 14);
        else if (header->code == LVN_COLUMNCLICK) {
            int col = ((NMLISTVIEW *)lp)->iSubItem;
            e->descending = e->sort == col && !e->descending;
            e->sort = col;
            ListView_SortItems(list, sort_finishes, (LPARAM)e);
            manager_buttons(h, e);
        } else if (header->code == LVN_KEYDOWN) {
            int key = ((NMLVKEYDOWN *)lp)->wVKey;
            if (key == VK_DELETE)
                manager_action(h, e, 17);
            if (key == 'A' && keydown(VK_CONTROL)) {
                e->updating = true;
                ListView_SetItemState(list, -1, LVIS_SELECTED, LVIS_SELECTED);
                e->updating = false;
                manager_buttons(h, e);
            }
        }
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    if (sample_command(h, e->pane, wp))
        return TRUE;
    int cmd = LOWORD(wp);
    if (cmd == 10 && HIWORD(wp) == EN_CHANGE) {
        int i = ListView_GetNextItem(list, -1, LVNI_SELECTED);
        list_finishes(h, e, id(row_item(list, i)), false);
    } else if (cmd == IDCANCEL)
        EndDialog(h, 0);
    else if (cmd == IDOK || cmd == 22) {
        if (cmd == 22) {
            int i = ListView_GetNextItem(list, -1, LVNI_SELECTED);
            if (i < 0 || ListView_GetSelectedCount(list) != 1)
                return TRUE;
            e->paint = string_value(id(row_item(list, i)));
        }
        EndDialog(h, 1);
    } else if (cmd >= 14 && cmd <= 23 && HIWORD(wp) == BN_CLICKED)
        manager_action(h, e, cmd);
    else
        return FALSE;
    return TRUE;
}
static bool commit_catalog(Json *next) {
    Json *before = app.catalog;
    app.catalog = next;
    if (!catalog_save()) {
        app.catalog = before;
        return false;
    }
    drop(before);
    return true;
}
void catalog_item_action(const char *id0, bool remove) {
    Json *saved = find_id(get(app.catalog, "customMaterials"), id0);
    if (!saved)
        return;
    if (remove &&
        native_prompt(app.main,
                      L"Delete this material from the User Catalog? Copies in saved plans will be kept.",
                      L"Delete Material", MB_YESNO | MB_ICONQUESTION) != IDYES)
        return;
    FinishManager e = {.user = true, .data = copy(app.catalog)};
    Json *items = get(e.data, "customMaterials");
    bool ok = false;
    if (remove) {
        EACH (items, i)
            if (is(at(items, i), "id", id0)) {
                remove_at(items, i);
                ok = true;
                break;
            }
    } else
        ok = manager_edit(app.main, &e, find_id(items, id0), 14) != NULL;
    if (ok) {
        discard_textures(e.data, true);
        if (commit_catalog(e.data)) {
            refresh();
            return;
        }
        notice(L"Could not save the User Catalog. Check the catalog location and its 16 MiB limit.");
    }
    drop(e.data);
}
void show_materials(bool user) {
    FinishManager e = {.user = user, .data = copy(user ? app.catalog : plan())};
    bool ok = native_dialog(app.instance, MAKEINTRESOURCEW(215), app.main, manager_proc, (LPARAM)&e) == IDOK;
    dispose_sample(e.pane);
    if (ok && user && e.dirty) {
        discard_textures(e.data, true);
        e.catalog = e.data;
        e.data = NULL;
    }
    if (ok && e.catalog) {
        ok = commit_catalog(e.catalog);
        if (ok) {
            e.catalog = NULL;
            refresh();
        } else
            notice(L"Could not save the User Catalog. Check the catalog location and its 16 MiB limit.");
    }
    if (ok && !user && e.dirty) {
        Json *p = plan();
        const char *parts[] = {"customMaterials", "textures", "materials"};
        for (int k = 0; k < COUNT(parts); k++) {
            Json *value = get(e.data, parts[k]);
            if (value)
                put(p, parts[k], copy(value));
        }
        // Painting previously unnamed rooms can add tags. Existing tags are
        // still referenced by the plan selection and room outlines.
        Json *tags = get(e.data, "roomTags");
        for (int i = count(get(p, "roomTags")); i < count(tags); i++)
            push(ensure(p, "roomTags", ARRAY), copy(at(tags, i)));
        changed(true);
    }
    if (ok && e.paint) {
        Json *m = catalog_material(plan(), str(e.paint));
        if (m)
            paint_activate(m);
    }
    drop(e.paint);
    drop(e.data);
    drop(e.catalog);
    drop(e.rows);
}
