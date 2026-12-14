#include "desktop.h"
#include <objbase.h>
#include <io.h>
#include <ctype.h>
#include <stdarg.h>
#include <time.h>

/* IFC local coordinates use metres, Z up and a north-positive Y axis. */
#define M 0.0254
enum { MAX_ENTITIES = 500000, MAX_PRODUCTS = 16384, MAX_POINTS = 4096 };
typedef struct {
    int *items, n;
} Refs;
typedef struct {
    Json *type;
    int set;
    double thickness;
    Refs walls[2];
} Assembly;
typedef struct {
    char (*used)[23];
    int capacity, unique;
} GuidSet;
typedef struct {
    FILE *file;
    Json *options, *materials;
    Assembly *sets;
    int nsets, history, site, site_pl, level_index;
    int wall_count, doors, windows, objects, plants, spaces, roofs, stairs, decks, railings, paving, fences;
    int slabs, piers;
    int style[18];
    int body_ctx, axis_ctx, footprint_ctx;
    int last, model, vertical, origin, floor, storey;
    const char *seed;
    GuidSet ids;
    bool failed;
} Writer;
static void append_ref(Refs *list, int item) {
    if (!(list->n % 64))
        list->items = resize(list->items, ((size_t)list->n + 64) * sizeof(int));
    list->items[list->n++] = item;
}
static void write_refs(FILE *f, Refs list) {
    fputc('(', f);
    for (int i = 0; i < list.n; i++)
        fprintf(f, "%s#%d", i ? "," : "", list.items[i]);
    fputc(')', f);
}
static int begin_entity(Writer *w, const char *name) {
    if (++w->last > MAX_ENTITIES || (w->last % 64 == 0 && _ftelli64(w->file) > LIMIT) || ferror(w->file))
        w->failed = true;
    fprintf(w->file, "#%d=%s(", w->last, name);
    return w->last;
}
static int entity(Writer *w, const char *name, const char *fmt, ...) {
    int item = begin_entity(w, name);
    va_list ap;
    va_start(ap, fmt);
    vfprintf(w->file, fmt, ap);
    va_end(ap);
    fputs(");\n", w->file);
    return item;
}
static void quoted(FILE *f, const char *s) {
    if (!s || !*s) {
        fputc('$', f);
        return;
    }
    wchar_t buf[256];
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
    wchar_t *p = n > COUNT(buf) ? resize(NULL, (size_t)n * sizeof(wchar_t)) : buf;
    wide(p, n, s);
    bool encoded = false;
    fputc('\'', f);
    for (int i = 0; i < 255 && p[i]; i++) {
        unsigned c = p[i];
        if (i == 254 && c >= 0xd800 && c <= 0xdbff)
            break;
        if (c >= 0xd800 && c <= 0xdbff && p[i + 1] >= 0xdc00 && p[i + 1] <= 0xdfff) {
            if (encoded)
                fputs("\\X0\\", f);
            encoded = false;
            unsigned scalar = 65536 + ((c - 0xd800) << 10) + (unsigned)p[++i] - 0xdc00;
            fprintf(f, "\\X4\\%08X\\X0\\", scalar);
            continue;
        }
        bool escape = c < 32 || c > 126;
        if (escape != encoded)
            fputs(escape ? "\\X2\\" : "\\X0\\", f);
        encoded = escape;
        if (escape)
            fprintf(f, "%04X", c);
        else {
            if (c == '\'' || c == '\\')
                fputc((int)c, f);
            fputc((int)c, f);
        }
    }
    if (encoded)
        fputs("\\X0\\", f);
    fputc('\'', f);
    if (p != buf)
        free(p);
}

/* The same mapping drives export and the set of recognized IFC fixtures on
   import. Keep the specific names before each category's default. */
typedef struct {
    const char *category, *terms, *entity, *kind;
} ObjectClass;
static const ObjectClass classes[] = {
    {"Plants", "", "IFCGEOGRAPHICELEMENT", "NOTDEFINED"},
    {"Electrical/Outlets", "data|cat 5|cat 6|cat5|cat6|ethernet|network", "IFCOUTLET", "DATAOUTLET"},
    {"Electrical/Outlets", "phone", "IFCOUTLET", "TELEPHONEOUTLET"},
    {"Electrical/Outlets", "tv|coax|cable|audio|video", "IFCOUTLET", "AUDIOVISUALOUTLET"},
    {"Electrical/Outlets", "", "IFCOUTLET", "POWEROUTLET"},
    {"Electrical/Switches", "dimmer", "IFCSWITCHINGDEVICE", "DIMMERSWITCH"},
    {"Electrical/Switches", "", "IFCSWITCHINGDEVICE", "TOGGLESWITCH"},
    {"Electrical/Devices", "smoke", "IFCSENSOR", "SMOKESENSOR"},
    {"Electrical/Devices", "co |carbon monoxide", "IFCSENSOR", "COSENSOR"},
    {"Electrical/Devices", "bell|chime", "IFCALARM", "BELL"},
    {"Electrical/Devices", "thermostat", "IFCUNITARYCONTROLELEMENT", "THERMOSTAT"},
    {"Electrical/Devices", "panel|breaker|load center", "IFCELECTRICDISTRIBUTIONBOARD", "DISTRIBUTIONBOARD"},
    {"Electrical/Devices", "meter", "IFCFLOWMETER", "ENERGYMETER"},
    {"Electrical/Devices", "speaker", "IFCAUDIOVISUALAPPLIANCE", "SPEAKER"},
    {"Electrical/Devices", "fan", "IFCFAN", "NOTDEFINED"},
    {"Electrical/Devices", "", "IFCELECTRICAPPLIANCE", "NOTDEFINED"},
    {"Lighting", "ceiling fan|fan with light", "IFCFAN", "NOTDEFINED"},
    {"Lighting", "flood|track|spot", "IFCLIGHTFIXTURE", "DIRECTIONSOURCE"},
    {"Lighting", "", "IFCLIGHTFIXTURE", "POINTSOURCE"},
    {"Appliances", "dishwasher", "IFCELECTRICAPPLIANCE", "DISHWASHER"},
    {"Appliances", "refrigerator|fridge|wine|beverage", "IFCELECTRICAPPLIANCE", "REFRIGERATOR"},
    {"Appliances", "freezer", "IFCELECTRICAPPLIANCE", "FREEZER"},
    {"Appliances", "microwave", "IFCELECTRICAPPLIANCE", "MICROWAVE"},
    {"Appliances", "range hood|stove hood", "IFCELECTRICAPPLIANCE", "NOTDEFINED"},
    {"Appliances", "range|cooktop|oven|stove", "IFCELECTRICAPPLIANCE", "ELECTRICCOOKER"},
    {"Appliances", "washer", "IFCELECTRICAPPLIANCE", "WASHINGMACHINE"},
    {"Appliances", "dryer", "IFCELECTRICAPPLIANCE", "TUMBLEDRYER"},
    {"Appliances", "", "IFCELECTRICAPPLIANCE", "NOTDEFINED"},
    {"Plumbing", "toilet|water closet|wc ", "IFCSANITARYTERMINAL", "TOILETPAN"},
    {"Plumbing", "bidet", "IFCSANITARYTERMINAL", "BIDET"},
    {"Plumbing", "urinal", "IFCSANITARYTERMINAL", "URINAL"},
    {"Plumbing", "shower", "IFCSANITARYTERMINAL", "SHOWER"},
    {"Plumbing", "tub|bath", "IFCSANITARYTERMINAL", "BATH"},
    {"Plumbing", "kitchen|bar sink|utility|farmhouse|laundry", "IFCSANITARYTERMINAL", "SINK"},
    {"Plumbing", "sink|basin|lavatory", "IFCSANITARYTERMINAL", "WASHHANDBASIN"},
    {"Plumbing", "", "IFCSANITARYTERMINAL", "NOTDEFINED"},
    {"Mechanical/Plumbing", "water heater", "IFCELECTRICAPPLIANCE", "FREESTANDINGWATERHEATER"},
    {"Mechanical/Plumbing", "pressure tank", "IFCTANK", "PRESSUREVESSEL"},
    {"Mechanical/Plumbing", "softener", "IFCTANK", "VESSEL"},
    {"Mechanical/Plumbing", "sump|pump", "IFCPUMP", "SUMPPUMP"},
    {"Mechanical/Plumbing", "floor drain", "IFCWASTETERMINAL", "FLOORWASTE"},
    {"Mechanical/Plumbing", "hose bib|spigot", "IFCVALVE", "DRAWOFFCOCK"},
    {"Mechanical/Plumbing", "shut-off|shutoff|valve", "IFCVALVE", "ISOLATING"},
    {"Mechanical/Plumbing", "", "IFCBUILDINGELEMENTPROXY", "NOTDEFINED"},
    {"Mechanical/HVAC", "air handler", "IFCUNITARYEQUIPMENT", "AIRHANDLER"},
    {"Mechanical/HVAC", "condenser|heat pump|mini-split|minisplit", "IFCUNITARYEQUIPMENT", "SPLITSYSTEM"},
    {"Mechanical/HVAC", "dehumidifier", "IFCUNITARYEQUIPMENT", "DEHUMIDIFIER"},
    {"Mechanical/HVAC", "boiler", "IFCBOILER", "WATER"},
    {"Mechanical/HVAC", "baseboard", "IFCSPACEHEATER", "CONVECTOR"},
    {"Mechanical/HVAC", "radiator", "IFCSPACEHEATER", "RADIATOR"},
    {"Mechanical/HVAC", "diffuser", "IFCAIRTERMINAL", "DIFFUSER"},
    {"Mechanical/HVAC", "grille|return", "IFCAIRTERMINAL", "GRILLE"},
    {"Mechanical/HVAC", "register|supply", "IFCAIRTERMINAL", "REGISTER"},
    {"Mechanical/HVAC", "erv|hrv|heat recovery", "IFCAIRTOAIRHEATRECOVERY", "NOTDEFINED"},
    {"Mechanical/HVAC", "", "IFCUNITARYEQUIPMENT", "NOTDEFINED"},
    {"Cabinets", "", "IFCFURNITURE", "NOTDEFINED"},
    {"Furniture", "hot tub|spa", "IFCSANITARYTERMINAL", "BATH"},
    {"Furniture", "bed | bed|crib|bunk", "IFCFURNITURE", "BED"},
    {"Furniture", "sofa|loveseat|sectional|couch|futon", "IFCFURNITURE", "SOFA"},
    {"Furniture", "desk", "IFCFURNITURE", "DESK"},
    {"Furniture", "chair|stool|bench|recliner|ottoman", "IFCFURNITURE", "CHAIR"},
    {"Furniture", "table|dining set|bistro", "IFCFURNITURE", "TABLE"},
    {"Furniture", "shel|bookcase|rod", "IFCFURNITURE", "SHELF"},
    {"Furniture", "file cabinet|filing", "IFCFURNITURE", "FILECABINET"},
    {"Furniture", "", "IFCFURNITURE", "NOTDEFINED"},
    {"Structure/Columns", "", "IFCCOLUMN", "COLUMN"},
    {"Structure", "", "IFCBUILDINGELEMENTPROXY", "NOTDEFINED"},
    {"Fireplaces", "", "IFCBUILDINGELEMENTPROXY", "NOTDEFINED"},
    {"Shapes", "", "IFCBUILDINGELEMENTPROXY", "NOTDEFINED"},
    {"", "", "IFCFURNISHINGELEMENT", NULL}};
static bool has_term(const char *name, const char *terms) {
    if (!*terms)
        return true;
    while (*terms) {
        size_t len = strcspn(terms, "|");
        for (const char *p = name; *p; p++)
            if (!_strnicmp(p, terms, len) &&
                !(len == 4 && !_strnicmp(terms, "bath", 4) && !_strnicmp(p, "bathroom", 8)))
                return true;
        terms += len;
        if (*terms)
            terms++;
    }
    return false;
}
static const ObjectClass *object_class(const char *category, const char *name) {
    if (!_strnicmp(category, "Outdoor", 7))
        category = "Furniture";
    for (int i = 0; i < COUNT(classes); i++) {
        const ObjectClass *rule = classes + i;
        if (!_strnicmp(category, rule->category, strlen(rule->category)) && has_term(name, rule->terms))
            return rule;
    }
    return &classes[COUNT(classes) - 1];
}

static bool object_entity(const char *cls) {
    for (int i = 0; i < COUNT(classes); i++)
        if (SAME(classes[i].entity, cls))
            return true;
    return false;
}
static const char alphabet[] = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
static bool guid_valid(const char *s) {
    return strlen(s) == 22 && s[0] >= '0' && s[0] <= '3' && strspn(s, alphabet) == 22;
}
void assign_project_id(Json *p) {
    GUID uuid;
    wchar_t value[40];
    char code[40];
    if (SUCCEEDED(CoCreateGuid(&uuid)) && StringFromGUID2(&uuid, value, COUNT(value)) == 39) {
        for (int i = 0; i < 36; i++)
            code[i] = (char)tolower((unsigned char)value[i + 1]);
        code[36] = 0;
        setstr(p, "ifcProjectId", code);
    }
}
static void compress(char code[23], uint64_t hi, uint64_t lo) {
    for (int i = 21; i >= 0; i--) {
        code[i] = alphabet[lo & 63];
        lo = (lo >> 6) | (hi << 58);
        hi >>= 6;
    }
    code[22] = 0;
}
static bool compress_project(const char *uuid, char code[23]) {
    uint64_t hi = 0, lo = 0;
    int n = 0;
    for (const char *p = uuid; *p; p++) {
        if (strchr("-{}", *p))
            continue;
        if (!isxdigit((unsigned char)*p) || n++ >= 32)
            return false;
        int c = tolower((unsigned char)*p);
        hi = (hi << 4) | (lo >> 60);
        lo = (lo << 4) | (unsigned)(c <= '9' ? c - '0' : c - 'a' + 10);
    }
    if (n != 32)
        return false;
    compress(code, hi, lo);
    return true;
}
static void expand_project(Json *p, const char *guid) {
    if (!guid_valid(guid))
        return;
    uint64_t hi = 0, lo = 0;
    for (int i = 0; i < 22; i++) {
        hi = (hi << 6) | (lo >> 58);
        lo = (lo << 6) | (unsigned)(strchr(alphabet, guid[i]) - alphabet);
    }
    char uuid[40];
    snprintf(uuid, sizeof uuid, "%08x-%04x-%04x-%04x-%012llx", (unsigned)(hi >> 32),
             (unsigned)(hi >> 16) & 65535, (unsigned)hi & 65535, (unsigned)(lo >> 48), lo & 0xffffffffffffull);
    setstr(p, "ifcProjectId", uuid);
}
/* Match the cyrb128 name hash and UTF-16 code units of the original IFC exporter. */
static void derive(const char *seed, const char *cls, const char *key, int suffix, char code[23]) {
    uint32_t a = 1779033703u, b = 3144134277u, c = 1013904242u, d = 2773480762u;
    const char *prefix = SAME(cls, "IFCWALL") || SAME(cls, "IFCRAILING")  ? "wall"
                         : SAME(cls, "IFCWINDOW") || SAME(cls, "IFCDOOR") ? "fill"
                         : SAME(cls, "IFCOPENINGELEMENT")                 ? "opening"
                         : SAME(cls, "IFCSTAIR")                          ? "stair"
                         : object_entity(cls)                             ? "object"
                         : SAME(cls, "IFCROOF")                           ? "roof"
                         : SAME(cls, "IFCBUILDINGSTOREY")                 ? "storey"
                         : SAME(cls, "IFCSPACE")                          ? "space"
                         : SAME(cls, "IFCRELVOIDSELEMENT")                ? "void"
                         : SAME(cls, "IFCRELFILLSELEMENT")                ? "fills"
                                                                          : cls;
    bool single = SAME(cls, "IFCSITE") || SAME(cls, "IFCBUILDING") || SAME(cls, "IFCPROJECT");
    char extra[24] = "";
    if (suffix)
        snprintf(extra, sizeof extra, "#%d", suffix);
    const char *fields[] = {seed, single ? "" : prefix, single ? "" : ":", key, extra};
    for (int i = 0; i < COUNT(fields); i++) {
        int len = MultiByteToWideChar(CP_UTF8, 0, fields[i], -1, NULL, 0);
        wchar_t tmp[256], *value = len > COUNT(tmp) ? resize(NULL, (size_t)len * sizeof(wchar_t)) : tmp;
        wide(value, len, fields[i]);
        for (int j = 0; j < len - (i != 0); j++) {
            uint32_t k = value[j];
            a = b ^ ((a ^ k) * 597399067u);
            b = c ^ ((b ^ k) * 2869860233u);
            c = d ^ ((c ^ k) * 951274213u);
            d = a ^ ((d ^ k) * 2716044179u);
        }
        if (value != tmp)
            free(value);
    }
    a = (c ^ (a >> 18)) * 597399067u;
    b = (d ^ (b >> 22)) * 2869860233u;
    c = (a ^ (c >> 17)) * 951274213u;
    d = (b ^ (d >> 19)) * 2716044179u;
    a ^= b ^ c ^ d;
    b ^= a;
    c ^= a;
    d ^= a;
    b = (b & 0xffff0fffu) | 0x5000u;
    c = (c & 0x3fffffffu) | 0x80000000u;
    compress(code, ((uint64_t)a << 32) | b, ((uint64_t)c << 32) | d);
}
static bool remember_guid(GuidSet *w, const char *guid) {
    if (2 * w->unique >= w->capacity) {
        int old = w->capacity;
        char (*before)[23] = w->used;
        w->capacity = old ? 2 * old : 256;
        w->unique = 0;
        w->used = resize(NULL, (size_t)w->capacity * sizeof *w->used);
        memset(w->used, 0, (size_t)w->capacity * sizeof *w->used);
        for (int i = 0; i < old; i++)
            if (*before[i])
                remember_guid(w, before[i]);
        free(before);
    }
    unsigned hash = 0;
    for (int i = 0; i < 22; i++)
        hash = hash * 31 + (unsigned char)guid[i];
    unsigned mask = (unsigned)w->capacity - 1, k = hash & mask;
    while (*w->used[k]) {
        if (SAME(guid, w->used[k]))
            return false;
        k = (k + 1) & mask;
    }
    memcpy(w->used[k], guid, 23);
    w->unique++;
    return true;
}
// An imported element keeps its GlobalId when moved. A new copy uses its own
// plan ID on export, even after the source is removed or reordered.
void prepare_ifc_copies(Json *copies, Json *move_into) {
    const char *fields[] = {"ifcGuid", "ifcPlatformGuid"};
    GuidSet ids = {0};
    Json *plans[] = {move_into, copies};
    for (int pass = move_into ? 0 : 1; pass < 2; pass++) {
        Json *p = plans[pass];
        EACH (p, i) {
            Json *group = at(p, i);
            if (group->kind != ARRAY)
                continue;
            EACH (group, j) {
                Json *o = at(group, j), *parts = get(get(o, "mulled"), "components");
                for (int n = -1; n < count(parts); n++) {
                    Json *item = n < 0 ? o : at(parts, n);
                    for (int k = 0; k < COUNT(fields); k++) {
                        const char *key = fields[k], *guid = text(item, key);
                        if (!*guid)
                            continue;
                        bool keep = move_into && guid_valid(guid) && remember_guid(&ids, guid);
                        if (pass && !keep)
                            unset(item, key);
                    }
                }
            }
        }
    }
    free(ids.used);
}
/* Preserve imported GlobalIds. Derive stable IDs for generated parts from their owner and role. */
static int root(Writer *w, const char *cls, const char *key, const char *guid, const char *name) {
    int ref = begin_entity(w, cls);
    char code[23] = {0};
    if (!guid || !guid_valid(guid) || !remember_guid(&w->ids, guid)) {
        int suffix = 0;
        do {
            derive(w->seed, cls, key, suffix, code);
            suffix = ref + suffix;
        } while (!remember_guid(&w->ids, code));
        guid = code;
    }
    fprintf(w->file, "'%s',#%d,", guid, w->history);
    quoted(w->file, name);
    fputs(",$,", w->file);
    return ref;
}
static void relate(Writer *w, const char *cls, const char *key, int a, int b) {
    root(w, cls, key, NULL, NULL);
    fprintf(w->file, "#%d,#%d);\n", a, b);
}
static void group(Writer *w, int parent, Refs *refs, bool contained) {
    if (!refs->n)
        return;
    char key[40];
    snprintf(key, sizeof key, "%d", parent);
    root(w, contained ? "IFCRELCONTAINEDINSPATIALSTRUCTURE" : "IFCRELAGGREGATES", key, NULL, NULL);
    if (!contained)
        fprintf(w->file, "#%d,", parent);
    write_refs(w->file, *refs);
    if (contained)
        fprintf(w->file, ",#%d", parent);
    fputs(");\n", w->file);
    free(refs->items);
    *refs = (Refs){0};
}
static int position(Writer *w, V p, double z, V dir) {
    int loc = entity(w, "IFCCARTESIANPOINT", "(%.10f,%.10f,%.10f)", p.x * M, -p.y * M, z * M);
    int axis = entity(w, "IFCDIRECTION", "(%.12f,%.12f,0.)", dir.x, -dir.y);
    return entity(w, "IFCAXIS2PLACEMENT3D", "#%d,#%d,#%d", loc, w->vertical, axis);
}
static int local(Writer *w, int parent, V p, double z, V dir) {
    int pos = position(w, p, z, dir);
    return parent ? entity(w, "IFCLOCALPLACEMENT", "#%d,#%d", parent, pos)
                  : entity(w, "IFCLOCALPLACEMENT", "$,#%d", pos);
}
static int line(Writer *w, const V *q, int n, bool closed) {
    Refs list = {0};
    for (int i = 0; i < n; i++) {
        if (i && dist(q[i - 1], q[i]) < .00001)
            continue;
        if (closed && i == n - 1 && dist(q[i], q[0]) < .00001)
            break;
        append_ref(&list, entity(w, "IFCCARTESIANPOINT", "(%.10f,%.10f)", q[i].x * M, -q[i].y * M));
    }
    if (closed && list.n)
        append_ref(&list, list.items[0]);
    int ref = begin_entity(w, "IFCPOLYLINE");
    write_refs(w->file, list);
    fputs(");\n", w->file);
    free(list.items);
    return ref;
}
static int solid(Writer *w, const V *q, int n, double h, int pos, int direction) {
    int polygon = line(w, q, n, true);
    int profile = entity(w, "IFCARBITRARYCLOSEDPROFILEDEF", ".AREA.,$,#%d", polygon);
    return entity(w, "IFCEXTRUDEDAREASOLID", "#%d,#%d,#%d,%.10f", profile, pos, direction, h * M);
}
static int shape(Writer *w, Refs list, double len) {
    int body = begin_entity(w, "IFCSHAPEREPRESENTATION");
    fprintf(w->file, "#%d,'Body','SweptSolid',", w->body_ctx);
    write_refs(w->file, list);
    fputs(");\n", w->file);
    if (len > 0) {
        V ends[] = {{0, 0}, {len, 0}};
        int curve = line(w, ends, 2, false);
        int axis = entity(w, "IFCSHAPEREPRESENTATION", "#%d,'Axis','Curve2D',(#%d)", w->axis_ctx, curve);
        return entity(w, "IFCPRODUCTDEFINITIONSHAPE", "$,$,(#%d,#%d)", axis, body);
    }
    return entity(w, "IFCPRODUCTDEFINITIONSHAPE", "$,$,(#%d)", body);
}

typedef enum {
    IS_NONE,
    IS_WALL,
    IS_RAIL,
    IS_DOOR,
    IS_WINDOW,
    IS_FLOOR,
    IS_ROOF,
    IS_ROOM,
    IS_OBJECT,
    IS_FIXTURE,
    IS_EQUIPMENT,
    IS_STAIR,
    IS_DECK,
    IS_GROUND,
    IS_PAVING,
    IS_FENCE,
    IS_LEAVES,
    IS_TRUNK
} Style;
static void style_item(Writer *w, int item, Style kind) {
    if (kind == IS_NONE || !item)
        return;
    static const struct {
        const char *label;
        double r, g, b, transparency;
    } finishes[] = {{"", 0, 0, 0},
                    {"Wall", .93, .92, .89},
                    {"Railing", .42, .4, .37},
                    {"Door", .58, .43, .29},
                    {"Window", .62, .8, .92, .55},
                    {"Floor", .74, .73, .7},
                    {"Roof", .33, .32, .31},
                    {"Space", .55, .75, .95, .85},
                    {"Furnishing", .8, .74, .64},
                    {"Fixture", .95, .95, .93},
                    {"Equipment", .72, .74, .76},
                    {"Stair", .66, .5, .34},
                    {"Decking", .55, .42, .3},
                    {"Terrain", .45, .6, .32},
                    {"Paving", .7, .69, .66},
                    {"Fence", .6, .47, .32},
                    {"Foliage", .3, .52, .24},
                    {"Trunk", .42, .3, .2}};
    if (!w->style[kind]) {
        int c =
            entity(w, "IFCCOLOURRGB", "$,%.3f,%.3f,%.3f", finishes[kind].r, finishes[kind].g, finishes[kind].b);
        int sh = entity(w, "IFCSURFACESTYLESHADING", "#%d,%.3f", c, finishes[kind].transparency);
        w->style[kind] = entity(w, "IFCSURFACESTYLE", "'%s',.BOTH.,(#%d)", finishes[kind].label, sh);
    }
    entity(w, "IFCSTYLEDITEM", "#%d,(#%d),$", item, w->style[kind]);
}
static int prism(Writer *w, const V *q, int n, double h, double len, Style kind) {
    int item = solid(w, q, n, h, w->origin, w->vertical);
    style_item(w, item, kind);
    return shape(w, (Refs){&item, 1}, len);
}
static int box(Writer *w, double start, double width, double depth, double height, Style kind) {
    double r = depth / 2;
    V q[] = {{start, -r}, {start + width, -r}, {start + width, r}, {start, r}};
    return prism(w, q, 4, height, 0, kind);
}
static int product(Writer *w, const char *cls, const char *key, const char *guid, const char *name,
                   const char *type, int pl, int rep, const char *tag) {
    int ref = root(w, cls, key, guid, name);
    quoted(w->file, type);
    fprintf(w->file, ",#%d,", pl);
    if (rep)
        fprintf(w->file, "#%d,", rep);
    else
        fputs("$,", w->file);
    quoted(w->file, tag);
    return ref;
}

static int reference_list(Writer *w, const char *name, Refs list) {
    int ref = begin_entity(w, name);
    write_refs(w->file, list);
    fputs(");\n", w->file);
    return ref;
}
static int representation(Writer *w, int context, const char *name, const char *kind, Refs items) {
    int ref = begin_entity(w, "IFCSHAPEREPRESENTATION");
    fprintf(w->file, "#%d,'%s','%s',", context, name, kind);
    write_refs(w->file, items);
    fputs(");\n", w->file);
    return ref;
}
static int body_items(Writer *w, Refs items, const char *kind) {
    int body = representation(w, w->body_ctx, "Body", kind, items);
    return entity(w, "IFCPRODUCTDEFINITIONSHAPE", "$,$,(#%d)", body);
}
static void properties(Writer *w, int object, const char *name, Refs list) {
    char key[96];
    snprintf(key, sizeof key, "%d/%s", object, name);
    int ps = root(w, "IFCPROPERTYSET", key, NULL, name);
    write_refs(w->file, list);
    fputs(");\n", w->file);
    root(w, "IFCRELDEFINESBYPROPERTIES", key, NULL, NULL);
    fprintf(w->file, "(#%d),#%d);\n", object, ps);
}
static int value_property(Writer *w, const char *name, const char *kind, const char *value) {
    int n = begin_entity(w, "IFCPROPERTYSINGLEVALUE");
    fprintf(w->file, "'%s',$,%s(", name, kind);
    quoted(w->file, value);
    fputs("),$);\n", w->file);
    return n;
}

/* Shape dimensions which a viewer can read and edit without a project file.
   Each set uses ordinary IFC values and an explicit list of permitted fields.
   Distances are expressed in the file's length units. Plan Y increases south. */
typedef struct {
    const char *name;
    const char *fields;
} Design;
static const Design stair_design = {
    "O3HD_Stair", "stype dx dy rrotation dwidth dtread dnosing drise rrisers dlength dbottom dgap douterRadius "
                  "dinnerRadius rtreadAngle rsplit sturn bdown brailLeft brailRight dskirtInset drailingHeight "
                  "drailHeight dtreadThickness bopenRisers bclosedBottom bfullHeight bshowArrow ssupport"};
static const Design deck_design = {
    "O3HD_Deck",
    "skind bslab dthickness dheight brailing drailingHeight drailOffset rsteps.edge rsteps.at dsteps.width "
    "dsteps.tread dsteps.rise rsteps.count bsteps.railLeft bsteps.railRight sdeckMaterial srailingMaterial "
    "srailingStyle dboardWidth dboardGap rboardAngle rborderPlanks bnoBorderAgainstWalls dmaxPlankLength "
    "doverhang sjoistSize djoistSpacing bbeams sbeamSize rbeamPlies sbeamPosition dbeamSpacing dbeamEdgeOffset "
    "bposts spostSize dpostSpacing bfootings bskirt smaterial"};
static const Design deck_edge_design = {
    "O3HD_DeckEdge",
    "dheight dthickness sdeckRail.edge sdeckRail.style ddeckRail.postSpacing bdeckRail.postToBeam slabel"};
static const Design slab_design = {
    "O3HD_Slab", "dfooting.depth dfooting.width dfooting.offset dfooting.chamferWidth dfooting.chamferHeight"};
static const Design paving_design = {
    "O3HD_Paving",
    "skind sshape dwidth draise dthickness smaterial slabel bcurb dcurbHeight dcurbWidth bspline"};
static const Design fence_design = {"O3HD_Fence", "sstyle dheight dpostSpacing bclosed smaterial bsmooth"};
static const Design terrain_design = {"O3HD_Terrain",
                                      "ddatum bpad dpadMargin dcontourInterval rprimaryEvery bshowContours "
                                      "blabelContours smaterial sskirtMaterial dskirt squality"};
static const Design opening_design = {"O3HD_Opening",
                                      "sstyle bhingeAtB bswingRight bleftHand breversed soperation"};
static const Design wall_design = {"O3HD_Wall", "skind dheightB bnoRoomDef bnoLocate"};
static const Design plane_design = {"O3HD_RoofPlane",
                                    "smaterial drafterDepth drafterSpacing dthickness rpitch dbaseHeight "
                                    "dbaseA.x dbaseA.y dbaseB.x dbaseB.y rup.x rup.y"};
static char design_field(const char **fields, char key[64]) {
    const char *start = *fields;
    if (!*start)
        return 0;
    const char *end = start + strcspn(start, " ");
    if (end - start <= 1 || end - start > 64)
        return 0;
    memcpy(key, start + 1, (size_t)(end - start - 1));
    key[end - start - 1] = 0;
    *fields = end + (*end == ' ');
    return *start;
}
static int control_points(Writer *w, const char *key, Json *points, bool elevations) {
    if (!count(points) || count(points) > MAX_POINTS || w->failed)
        return 0;
    int ref = begin_entity(w, "IFCPROPERTYLISTVALUE");
    fprintf(w->file, "'%s','Plan coordinates in project length units',(", key);
    EACH (points, i) {
        Json *item = at(points, i);
        V q = elevations ? pt(item, "p") : xy(item);
        fprintf(w->file, "%sIFCLENGTHMEASURE(%.10f),IFCLENGTHMEASURE(%.10f)", i ? "," : "", q.x * M, q.y * M);
        if (elevations)
            fprintf(w->file, ",IFCLENGTHMEASURE(%.10f)", num(item, "z") * M);
    }
    fputs("),$);\n", w->file);
    return ref;
}
static void write_design(Writer *w, int target, Json *o, Design spec) {
    if (!o || !target || w->failed)
        return;
    int items[64], n = 0;
    char key[64], kind;
    while (n < COUNT(items) - 2 && (kind = design_field(&spec.fields, key)) != 0) {
        if (SAME(spec.name, paving_design.name) && SAME(key, "material")) {
            items[n++] = value_property(w, key, "IFCLABEL", site_surface(plan(), o));
            continue;
        }
        Json *x = property(o, key);
        if (!x)
            continue;
        if (kind == 's' && *str(x))
            items[n++] = value_property(w, key, "IFCLABEL", str(x));
        else if (kind == 'b' && x->kind == J_BOOL)
            items[n++] =
                entity(w, "IFCPROPERTYSINGLEVALUE", "'%s',$,IFCBOOLEAN(.%c.),$", key, x->number ? 'T' : 'F');
        else if ((kind == 'd' || kind == 'r') && x->kind == NUMBER && isfinite(x->number))
            items[n++] =
                entity(w, "IFCPROPERTYSINGLEVALUE", "'%s',$,%s(%.12f),$", key,
                       kind == 'd' ? "IFCLENGTHMEASURE" : "IFCREAL", x->number * (kind == 'd' ? M : 1));
    }
    if (SAME(spec.name, terrain_design.name)) {
        int border = control_points(w, "Perimeter", get(o, "perimeter"), false);
        int samples = control_points(w, "Survey", get(o, "points"), true);
        if (border)
            items[n++] = border;
        if (samples)
            items[n++] = samples;
    } else if (SAME(spec.name, fence_design.name) || SAME(spec.name, paving_design.name)) {
        int path = control_points(w, "Path", get(o, "pts"), false);
        if (path)
            items[n++] = path;
    }
    if (n)
        properties(w, target, spec.name, (Refs){items, n});
}
static void external_property(Writer *w, int object, const char *name, const char *type, bool ext) {
    int props[2], n = 0;
    if (type && *type)
        props[n++] = value_property(w, "Reference", "IFCIDENTIFIER", type);
    props[n++] = entity(w, "IFCPROPERTYSINGLEVALUE", "'IsExternal',$,IFCBOOLEAN(.%c.),$", ext ? 'T' : 'F');
    properties(w, object, name, (Refs){props, n});
}
static bool include_part(Writer *w, const char *key) {
    return option(w->options, key, true);
}
static void compound_angle(FILE *f, Json *settings0, const char *key, double max_angle) {
    if (!get(settings0, key) || get(settings0, key)->kind != NUMBER) {
        fputc('$', f);
        return;
    }
    double d = clamp(num(settings0, key), -max_angle, max_angle);
    int64_t i = (int64_t)round(d * 3600000000.);
    fprintf(f, "(%d,%d,%d,%d)", (int)(i / 3600000000LL), (int)((i / 60000000) % 60), (int)((i / 1000000) % 60),
            (int)(i % 1000000));
}

static int material_ref(Writer *w, const char *key, const char *fallback) {
    const char *name = text(material_def(app.lib, plan(), key), "name");
    if (!*name)
        name = *fallback ? fallback : "Generic Wall";
    int ref = (int)num(w->materials, name);
    if (ref)
        return ref;
    ref = begin_entity(w, "IFCMATERIAL");
    quoted(w->file, name);
    fputs(",$,$);\n", w->file);
    setnum(w->materials, name, ref);
    return ref;
}
static int layer_set(Writer *w, Json *type, double width) {
    Refs layers = {0};
    Json *source = get(type, "layers");
    int n = count(source);
    for (int i = 0; i < (n ? n : 1); i++) {
        Json *l = at(source, i);
        const char *name = *text(l, "name") ? text(l, "name") : "Core";
        double th = number(l, "thickness", width);
        if (th <= 0)
            continue;
        int mat = material_ref(w, text(l, "material"), n ? name : "Generic Wall");
        int ref = begin_entity(w, "IFCMATERIALLAYER");
        fprintf(w->file, "#%d,%.10f,%s,", mat, th * M, is(l, "role", "air") ? ".T." : "$");
        quoted(w->file, name);
        fputs(",$,", w->file);
        quoted(w->file, text(l, "role"));
        fputs(",$);\n", w->file);
        append_ref(&layers, ref);
    }
    int set = begin_entity(w, "IFCMATERIALLAYERSET");
    write_refs(w->file, layers);
    fputc(',', w->file);
    quoted(w->file, *text(type, "name") ? text(type, "name") : "Generic Wall");
    fputs(",$);\n", w->file);
    free(layers.items);
    return set;
}
static void wall_assembly(Writer *w, int ref, Json *wall, Json *type) {
    double width = type_width(type);
    if (width <= 0) {
        width = num(wall, "thickness");
        type = NULL;
    }
    int i = 0;
    for (; i < w->nsets; i++)
        if (w->sets[i].type == type && fabs(w->sets[i].thickness - width) < 1e-7)
            break;
    if (i == w->nsets) {
        if (i >= MAX_PRODUCTS) {
            w->failed = true;
            return;
        }
        if (!(i % 32))
            w->sets = resize(w->sets, ((size_t)i + 32) * sizeof *w->sets);
        w->sets[i] = (Assembly){.type = type, .thickness = width, .set = layer_set(w, type, width)};
        w->nsets++;
    }
    append_ref(&w->sets[i].walls[type && flag(wall, "reverseLayers")], ref);
}
static void export_assemblies(Writer *w) {
    for (int i = 0; i < w->nsets; i++) {
        Assembly *a = w->sets + i;
        for (int side = 0; side < 2; side++) {
            Refs walls = a->walls[side];
            if (!walls.n)
                continue;
            if (!w->failed) {
                int usage = entity(w, "IFCMATERIALLAYERSETUSAGE", "#%d,.AXIS2.,.%s.,%.10f,$", a->set,
                                   side ? "NEGATIVE" : "POSITIVE", (side ? .5 : -.5) * M * a->thickness);
                char key[256];
                snprintf(key, sizeof key, "%s/%d/%.6f", id(a->type), side, a->thickness);
                root(w, "IFCRELASSOCIATESMATERIAL", key, NULL, NULL);
                write_refs(w->file, walls);
                fprintf(w->file, ",#%d);\n", usage);
            }
            free(walls.items);
        }
    }
    free(w->sets);
    drop(w->materials);
}
static const char *operation(Json *o) {
    const char *style = text(o, "style");
    char label0[512];
    format_utf8(label0, sizeof label0, "%.240s %.240s", style,
                text(find_id(get(app.lib.data, "styles"), style), "label"));
    if (is(o, "kind", "window")) {
        if (!*style || has_term(label0, "double-hung|double hung|single-hung|single hung|awning|hopper"))
            return "DOUBLE_PANEL_HORIZONTAL";
        if (has_term(label0, "slider|sliding|double casement"))
            return "DOUBLE_PANEL_VERTICAL";
        if (has_term(label0, "casement|picture|fixed"))
            return "SINGLE_PANEL";
        return "NOTDEFINED";
    }
    if (has_term(label0, "garage|overhead|roll"))
        return "ROLLINGUP";
    if (has_term(label0, "bifold|folding"))
        return "FOLDING_TO_LEFT";
    if (has_term(label0, "pocket|slid|barn|patio"))
        return "SLIDING_TO_LEFT";
    if (has_term(label0, "double|french"))
        return "DOUBLE_DOOR_SINGLE_SWING";
    return flag(o, "hingeAtB") != flag(o, "swingRight") ? "SINGLE_SWING_LEFT" : "SINGLE_SWING_RIGHT";
}
static bool outer_stretch(const Faces *f, Json *w, Json *opening) {
    V start = pt(w, "a"), u = unit(vec(w));
    for (int i = 0; i < f->edges; i++) {
        Stretch e = f->edge[i];
        if (e.wall != w || ((e.left < 0) == (e.right < 0)))
            continue;
        if (!opening)
            return true;
        double a = dot(sub(e.a, start), u), b = dot(sub(e.b, start), u), s = num(opening, "offset");
        if (s >= fmin(a, b) - .5 && s <= fmax(a, b) + .5)
            return true;
    }
    return false;
}
static void export_opening(Writer *w, Refs *parts, Json *o, Json *wall, int wallref, int parent, bool ext) {
    double width = num(o, "width"), height = num(o, "height");
    if (width <= 0 || height <= 0)
        return;
    V east = v(1, 0);
    bool door = is(o, "kind", "door"), empty = is(o, "kind", "opening");
    int pl = local(w, parent, v(num(o, "offset") - width * .5, 0), num(o, "sill"), east);
    int body = box(w, 0, width, num(wall, "thickness") + 2, height, IS_NONE);
    int opening = product(w, "IFCOPENINGELEMENT", id(o), empty ? text(o, "ifcGuid") : NULL, "Opening", NULL, pl,
                          body, NULL);
    fputs(",.OPENING.);\n", w->file);
    relate(w, "IFCRELVOIDSELEMENT", id(o), wallref, opening);
    if (empty) {
        write_design(w, opening, o, opening_design);
        return;
    }
    bool reverse = door && !flag(o, "swingRight");
    pl = local(w, pl, v(reverse ? width : 0, 0), 0, reverse ? v(-1, 0) : east);
    body = box(w, 0, width, door ? 1.75 : 3, height, door ? IS_DOOR : IS_WINDOW);
    const char *style = text(o, "style");
    const char *label0 = text(find_id(get(app.lib.data, "styles"), style), "label");
    if (!*label0)
        label0 = door ? "Door" : "Window";
    char name[384];
    format_utf8(name, sizeof name, "%.255s %.0fx%.0f", label0, width, height);
    int fill =
        product(w, door ? "IFCDOOR" : "IFCWINDOW", id(o), text(o, "ifcGuid"), name, label0, pl, body, style);
    fprintf(w->file, ",%.10f,%.10f,.%s.,.%s.,$);\n", height * M, width * M, door ? "DOOR" : "WINDOW",
            operation(o));
    external_property(w, fill, door ? "Pset_DoorCommon" : "Pset_WindowCommon", NULL, ext);
    if (door)
        w->doors++;
    else
        w->windows++;
    write_design(w, fill, o, opening_design);
    relate(w, "IFCRELFILLSELEMENT", id(o), opening, fill);
    append_ref(parts, fill);
}
static void export_walls(Writer *w, Refs *parts, Json *level, const Faces *rooms) {
    Json *walls = get(plan(), "walls"), *ops = get(plan(), "openings");
    EACH (walls, i) {
        Json *obj = at(walls, i);
        if (w->failed)
            return;
        if (!is(obj, "levelId", id(level)) || is(obj, "kind", "divider") || num(obj, "height") <= 0 ||
            num(obj, "thickness") <= 0 || length(vec(obj)) < .01)
            continue;
        V a = pt(obj, "a"), u = unit(vec(obj)), q[4];
        outline(walls, obj, q);
        for (int j = 0; j < 4; j++) {
            V d = sub(q[j], a);
            q[j] = v(dot(d, u), cross(u, d));
        }
        bool deck = is(obj, "kind", "deck-railing");
        if (deck && !include_part(w, "decks"))
            continue;
        double base = -INFINITY;
        if (deck)
            for (int j = 0; j < rooms->edges; j++) {
                Stretch edge = rooms->edge[j];
                if (edge.wall != obj)
                    continue;
                int adjacent[] = {edge.left, edge.right};
                for (int k = 0; k < 2; k++) {
                    int at0 = adjacent[k];
                    Json *tag = at0 >= 0 && at0 < rooms->n ? rooms->room[at0].tag : NULL;
                    if (is_platform(plan(), tag))
                        base = fmax(base, platform_height(plan(), tag));
                }
            }
        int pl = local(w, w->floor, a, isfinite(base) ? base : 0, u);
        bool rail = is(obj, "kind", "railing") || deck;
        bool ext = outer_stretch(rooms, obj, NULL);
        const char *kind = str(get(get(app.lib.data, "wallKinds"), text(obj, "kind")));
        Json *type = find_id(get(plan(), "wallTypes"), text(obj, "typeId"));
        const char *name = text(type, "name");
        if (!*name)
            name = *kind ? kind : ext ? "Exterior Wall" : "Interior Wall";
        int body;
        Json *cfg = get(obj, "deckRail");
        if (deck && (is(cfg, "edge", "open") || is(cfg, "edge", "steps"))) {
            V ends[] = {v(0, 0), v(length(vec(obj)), 0)};
            int curve = line(w, ends, 2, false);
            int axis = representation(w, w->axis_ctx, "Axis", "Curve2D", (Refs){&curve, 1});
            body = entity(w, "IFCPRODUCTDEFINITIONSHAPE", "$,$,(#%d)", axis);
        } else
            body = prism(w, q, 4, num(obj, "height"), length(vec(obj)), rail ? IS_RAIL : IS_WALL);
        int ref = product(w, rail ? "IFCRAILING" : "IFCWALL", id(obj), text(obj, "ifcGuid"), name,
                          *kind ? kind : text(type, "name"), pl, body, id(obj));
        fputs(rail ? ",.GUARDRAIL.);\n" : ",.STANDARD.);\n", w->file);
        append_ref(parts, ref);
        write_design(w, ref, obj, wall_design);
        if (deck)
            write_design(w, ref, obj, deck_edge_design);
        if (rail) {
            w->railings++;
            continue;
        }
        w->wall_count++;
        wall_assembly(w, ref, obj, type);
        external_property(w, ref, "Pset_WallCommon", text(type, "name"), ext);
        EACH (ops, j) {
            Json *op = at(ops, j);
            if (w->failed)
                return;
            if (is(op, "wallId", id(obj)))
                export_opening(w, parts, op, obj, ref, pl, outer_stretch(rooms, obj, op));
        }
    }
}

static void space_quantities(Writer *w, int space, const char *key, double height, double perimeter,
                             double gross, double net) {
    int list[] = {entity(w, "IFCQUANTITYLENGTH", "'Height',$,$,%.10f,$", height * M),
                  entity(w, "IFCQUANTITYLENGTH", "'FinishCeilingHeight',$,$,%.10f,$", height * M),
                  entity(w, "IFCQUANTITYLENGTH", "'GrossPerimeter',$,$,%.10f,$", perimeter * M),
                  entity(w, "IFCQUANTITYAREA", "'GrossFloorArea',$,$,%.10f,$", gross * M * M),
                  entity(w, "IFCQUANTITYAREA", "'NetFloorArea',$,$,%.10f,$", net * M * M),
                  entity(w, "IFCQUANTITYVOLUME", "'NetVolume',$,$,%.10f,$", net * height * M * M * M)};
    int qty = root(w, "IFCELEMENTQUANTITY", key, NULL, "Qto_SpaceBaseQuantities");
    fputs("$,", w->file);
    write_refs(w->file, (Refs){list, COUNT(list)});
    fputs(");\n", w->file);
    root(w, "IFCRELDEFINESBYPROPERTIES", key, NULL, NULL);
    fprintf(w->file, "(#%d),#%d);\n", space, qty);
}
static void export_rooms(Writer *w, Refs *parts, Json *l, const Faces *rooms) {
    Refs spaces = {0};
    for (int i = 0; i < rooms->n && !w->failed; i++) {
        const Room *r = rooms->room + i;
        if (r->n < 3 || r->n > MAX_POINTS)
            continue;
        char key[512], label0[40];
        format_utf8(key, sizeof key, "%.210s/%d/%.210s", id(l), i, id(r->tag));
        snprintf(label0, sizeof label0, "%d", (w->level_index + 1) * 100 + i + 1);
        const char *name = room_name(app.lib, plan(), r->tag), *kind = room_kind(app.lib, plan(), r->tag);
        V *ring = resize(NULL, sizeof *ring * (size_t)r->n);
        double height = 1e10, perimeter = 0;
        for (int j = 0; j < r->n; j++) {
            int edge = r->edges[j];
            Stretch e = rooms->edge[edge / 2];
            ring[j] = (edge & 1) ? e.b : e.a;
            Json *wall = e.wall;
            V start = pt(wall, "a");
            double a = wall_top(wall, dist(e.a, start)), b = wall_top(wall, dist(e.b, start));
            if (a > 0 && b > 0)
                height = fmin(height, fmin(a, b));
            perimeter += dist(r->p[j], r->p[(j + 1) % r->n]);
        }
        bool platform = is_platform(plan(), r->tag);
        double gross = fabs(ring_area(ring, r->n)), depth = num(l, "floorThickness");
        if (height >= 1e10)
            height = number(l, "height", 96);
        if (!platform && include_part(w, "slabs") && depth > 0 && !SAME(kind, "open-below")) {
            int pl = local(w, w->floor, v(0, 0), -depth, v(1, 0));
            char floor0[512];
            format_utf8(floor0, sizeof floor0, "Floor: %.480s", name);
            int ref = product(w, "IFCSLAB", key, NULL, floor0, NULL, pl,
                              prism(w, ring, r->n, depth, 0, IS_FLOOR), NULL);
            fputs(",.FLOOR.);\n", w->file);
            append_ref(parts, ref);
        }
        free(ring);
        if (!include_part(w, "spaces") || (platform && !include_part(w, "decks")))
            continue;
        int pl = local(w, w->floor, v(0, 0), platform ? platform_height(plan(), r->tag) : 0, v(1, 0));
        const char *type = text(r->tag, "type");
        bool ext = platform || SAME(kind, "porch") || SAME(kind, "exterior");
        int space0 = product(w, "IFCSPACE", key, text(r->tag, "ifcGuid"), label0, type, pl,
                             prism(w, r->p, r->n, height, 0, IS_ROOM), name);
        fprintf(w->file, ",.ELEMENT.,.%s.,$);\n", ext ? "EXTERNAL" : "INTERNAL");
        append_ref(&spaces, space0);
        w->spaces++;
        space_quantities(w, space0, key, height, perimeter, gross, fabs(r->area));
        external_property(w, space0, "Pset_SpaceCommon", type, ext);
    }
    group(w, w->storey, &spaces, false);
}

/* Faceted solids share their point references. The top, underside and
   side faces then use each directed edge once, including shaft openings. */
typedef struct {
    int *top, *bottom, n;
} Rim;
static int boundary(Writer *w, int *pts, int n, bool inner) {
    int loop = reference_list(w, "IFCPOLYLOOP", (Refs){pts, n});
    return entity(w, inner ? "IFCFACEBOUND" : "IFCFACEOUTERBOUND", "#%d,.T.", loop);
}
static int shell_point(Writer *w, V p, double z) {
    return entity(w, "IFCCARTESIANPOINT", "(%.10f,%.10f,%.10f)", p.x * M, -p.y * M, z * M);
}
static void reverse_ids(int *list, int n) {
    for (int i = 1; i < (n + 1) / 2; i++) {
        int tmp = list[i];
        list[i] = list[n - i];
        list[n - i] = tmp;
    }
}
static int prism_brep(Writer *w, V *q, int n, double *top, double depth, Json *roof, double base, Style kind) {
    Json *holes = roof ? roof_openings(roof) : NULL;
    if (!q || (!roof && !top) || n < 3 || n > MAX_POINTS || depth <= 0 || fabs(ring_area(q, n)) < 1e-8 ||
        w->failed)
        return 0;
    if (count(holes) > 256) {
        w->failed = true;
        return 0;
    }
    Rim *rims = resize(NULL, ((size_t)count(holes) + 1) * sizeof *rims);
    Refs upper = {0}, lower = {0}, faces = {0};
    int nr = 0;
    for (int h = -1; h < count(holes) && !w->failed; h++) {
        Json *pts = at(holes, h);
        int size = h < 0 ? n : count(pts);
        if (size < 3 || size > MAX_POINTS)
            continue;
        V *poly = h < 0 ? q : resize(NULL, (size_t)size * sizeof *poly);
        if (h >= 0)
            EACH (pts, i)
                poly[i] = xy(at(pts, i));
        double area = ring_area(poly, size);
        int *ids = resize(NULL, (size_t)size * 2 * sizeof(int));
        Rim r = {ids, ids + size, 0};
        V last = {0};
        for (int k = 0; k < size; k++) {
            int i = (area > 0) == (h < 0) && k ? size - k : k;
            V p = poly[i];
            if (k && (dist(p, last) < .00001 || dist(poly[0], p) < .00001))
                continue;
            last = p;
            double z = roof ? roof_z(roof, p) - base : top[i];
            r.top[r.n] = shell_point(w, p, z);
            r.bottom[r.n++] = shell_point(w, p, z - depth);
        }
        if (h >= 0)
            free(poly);
        if (r.n < 3 || fabs(area) < 1e-8) {
            free(ids);
            if (h < 0)
                break;
            continue;
        }
        rims[nr++] = r;
        append_ref(&upper, boundary(w, r.top, r.n, h >= 0));
        reverse_ids(r.bottom, r.n);
        append_ref(&lower, boundary(w, r.bottom, r.n, h >= 0));
        reverse_ids(r.bottom, r.n);
    }
    if (nr) {
        append_ref(&faces, reference_list(w, "IFCFACE", upper));
        append_ref(&faces, reference_list(w, "IFCFACE", lower));
    }
    free(upper.items);
    free(lower.items);
    for (int j = 0; j < nr; j++) {
        Rim r = rims[j];
        for (int i = 0; i < r.n && !w->failed; i++) {
            int k = (i + 1) % r.n, side[] = {r.bottom[i], r.bottom[k], r.top[k], r.top[i]};
            int border = boundary(w, side, 4, false);
            append_ref(&faces, reference_list(w, "IFCFACE", (Refs){&border, 1}));
        }
        free(r.top);
    }
    free(rims);
    if (!nr || w->failed) {
        free(faces.items);
        return 0;
    }
    int shell = reference_list(w, "IFCCLOSEDSHELL", faces);
    free(faces.items);
    int item = entity(w, "IFCFACETEDBREP", "#%d", shell);
    style_item(w, item, kind);
    return item;
}
static void export_roofs(Writer *w, Refs *parts, Json *l) {
    if (!include_part(w, "roofs"))
        return;
    Json *roofs = get(plan(), "roofPlanes");
    Refs slabs = {0};
    bool flat0 = true;
    EACH (roofs, i) {
        Json *o = at(roofs, i), *ring = get(o, "outline");
        if (w->failed)
            break;
        if (!is(o, "levelId", id(l)) || count(ring) < 3 || count(ring) > MAX_POINTS)
            continue;
        V *q = resize(NULL, (size_t)count(ring) * sizeof *q);
        EACH (ring, j)
            q[j] = xy(at(ring, j));
        int brep = prism_brep(w, q, count(ring), NULL, fmax(.1, number(o, "thickness", 8)), o,
                              num(l, "elevation"), IS_ROOF);
        free(q);
        if (!brep)
            continue;
        if (fabs(num(o, "pitch")) > 1e-6)
            flat0 = false;
        int pl = local(w, w->floor, v(0, 0), 0, v(1, 0));
        char label0[48];
        snprintf(label0, sizeof label0, "Roof Plane %d", slabs.n + 1);
        int slab = product(w, "IFCSLAB", id(o), text(o, "ifcGuid"), label0, NULL, pl,
                           body_items(w, (Refs){&brep, 1}, "Brep"), id(o));
        fputs(",.ROOF.);\n", w->file);
        write_design(w, slab, o, plane_design);
        append_ref(&slabs, slab);
        w->roofs++;
    }
    if (slabs.n) {
        int pl = local(w, w->floor, v(0, 0), 0, v(1, 0));
        int ref = product(w, "IFCROOF", id(l), NULL, "Roof", NULL, pl, 0, NULL);
        fprintf(w->file, ",.%s.);\n", flat0 ? "FLAT_ROOF" : "NOTDEFINED");
        group(w, ref, &slabs, false);
        append_ref(parts, ref);
    }
}
static int rail_solid(Writer *w, V a, V b, double za, double zb, double height, double thick, Style style0) {
    V offset = mul(perp(unit(sub(b, a))), thick * .5);
    V q[4] = {add(a, offset), add(b, offset), sub(b, offset), sub(a, offset)};
    double z[4] = {za + height, zb + height, zb + height, za + height};
    return prism_brep(w, q, 4, z, height, NULL, 0, style0);
}
static void export_rail(Writer *w, Refs *parts, Json *owner, RailList rails, double base, bool deck) {
    Refs items = {0};
    int run = 0;
    for (int i = 0; i < rails.n && !w->failed; i++) {
        RailRun r = rails.runs[i];
        int solid0 = rail_solid(w, r.a, r.b, r.za - base, r.zb - base, r.height, deck ? 2 : 1.5, IS_RAIL);
        if (solid0)
            append_ref(&items, solid0);
        if (!items.n || (!deck && !r.end && i + 1 < rails.n))
            continue;
        int pl = local(w, w->floor, v(0, 0), 0, v(1, 0));
        char key[384], label0[64];
        format_utf8(key, sizeof key, "%.325s/rail/%d", id(owner), ++run);
        snprintf(label0, sizeof label0, "%s %d", deck ? "Deck Railing" : "Handrail", run);
        int ref = product(w, "IFCRAILING", key, NULL, label0, deck ? "Deck Rail" : "Handrail", pl,
                          body_items(w, items, "Brep"), NULL);
        fprintf(w->file, ",.%s.);\n", deck ? "GUARDRAIL" : "HANDRAIL");
        append_ref(parts, ref);
        items.n = 0;
        w->railings++;
    }
    free(items.items);
}

typedef struct {
    Writer *w;
    Json *o;
    Refs flight, parts;
    double base, step, length;
    int flights, landings;
    bool deck;
} StairParts;
static void close_flight(StairParts *s) {
    if (!s->flight.n)
        return;
    Writer *w = s->w;
    bool ramp = is(s->o, "type", "ramp");
    char key[384], name[64];
    format_utf8(key, sizeof key, "%.320s/flight/%d", id(s->o), ++s->flights);
    snprintf(name, sizeof name, "Flight %d", s->flights);
    int pl = local(w, w->floor, v(0, 0), 0, v(1, 0));
    int shape0 = body_items(w, s->flight, "Brep");
    int ref = product(w, ramp ? "IFCRAMPFLIGHT" : "IFCSTAIRFLIGHT", key, NULL, name, NULL, pl, shape0, NULL);
    if (ramp)
        fputs(",.STRAIGHT.);\n", w->file);
    else {
        const char *type = is(s->o, "type", "spiral")   ? "SPIRAL"
                           : is(s->o, "type", "curved") ? "CURVED"
                           : is(s->o, "type", "winder") ? "WINDER"
                                                        : "STRAIGHT";
        fprintf(w->file, ",%d,%d,%.10f,%.10f,.%s.);\n", s->flight.n + 1, s->flight.n, fmax(.01, s->step) * M,
                fmax(.01, s->length) * M, type);
    }
    append_ref(&s->parts, ref);
    s->flight.n = 0;
}
static void stair_part(void *ctx, const Tread *t) {
    StairParts *s = ctx;
    Writer *w = s->w;
    if (t->count < 3 || t->count > MAX_POINTS || w->failed)
        return;
    double *top = resize(NULL, (size_t)t->count * sizeof(double));
    double thick = number(s->o, "treadThickness", 1);
    double depth = t->ramp                    ? 6
                   : t->landing               ? fmax(6.75, thick)
                   : flag(s->o, "openRisers") ? thick
                                              : fmax(t->step, thick);
    for (int i = 0; i < t->count; i++)
        top[i] = t->top - s->base - ((t->ramp && i < 2) ? t->step : 0);
    int item = prism_brep(w, t->points, t->count, top, depth, NULL, 0, IS_STAIR);
    free(top);
    if (!item)
        return;
    if (t->landing) {
        close_flight(s);
        int pl = local(w, w->floor, v(0, 0), 0, v(1, 0));
        char key[384], name[64];
        format_utf8(key, sizeof key, "%.320s/landing/%d", id(s->o), ++s->landings);
        snprintf(name, sizeof name, "Landing %d", s->landings);
        int slab =
            product(w, "IFCSLAB", key, NULL, name, NULL, pl, body_items(w, (Refs){&item, 1}, "Brep"), NULL);
        fputs(",.LANDING.);\n", w->file);
        append_ref(&s->parts, slab);
    } else {
        s->step = t->step;
        s->length = t->end - t->start;
        append_ref(&s->flight, item);
    }
}
static void finish_stair(Writer *w, Refs *parts, StairParts *s) {
    close_flight(s);
    free(s->flight.items);
    if (!s->parts.n)
        return;
    if (is(s->o, "type", "landing") && s->parts.n == 1) {
        write_design(w, s->parts.items[0], s->o, stair_design);
        append_ref(parts, s->parts.items[0]);
        free(s->parts.items);
    } else {
        static const struct {
            const char *type, *label, *kind;
        } stairs[] = {{"straight", "Straight Stair", "STRAIGHT_RUN_STAIR"},
                      {"l", "L-Shaped Stair", "QUARTER_TURN_STAIR"},
                      {"u", "U-Shaped Stair", "HALF_TURN_STAIR"},
                      {"winder", "Winder Stair", "QUARTER_WINDING_STAIR"},
                      {"spiral", "Spiral Stair", "SPIRAL_STAIR"},
                      {"curved", "Curved Stair", "CURVED_RUN_STAIR"},
                      {"ramp", "Ramp", "STRAIGHT_RUN_RAMP"},
                      {"landing", "Landing", "NOTDEFINED"}};
        bool ramp = is(s->o, "type", "ramp");
        int k = 0;
        for (int i = 1; i < COUNT(stairs); i++)
            if (is(s->o, "type", stairs[i].type))
                k = i;
        const char *label0 = s->deck ? "Deck Steps" : stairs[k].label;
        int pl = local(w, w->floor, v(0, 0), 0, v(1, 0));
        int whole = product(w, ramp ? "IFCRAMP" : "IFCSTAIR", id(s->o), s->deck ? NULL : text(s->o, "ifcGuid"),
                            label0, text(s->o, "type"), pl, 0, id(s->o));
        fprintf(w->file, ",.%s.);\n", stairs[k].kind);
        if (!s->deck)
            write_design(w, whole, s->o, stair_design);
        group(w, whole, &s->parts, false);
        append_ref(parts, whole);
    }
    w->stairs++;
}
static void export_stairs(Writer *w, Refs *parts, Json *l) {
    if (!include_part(w, "stairs"))
        return;
    Json *a = get(plan(), "stairs");
    EACH (a, i) {
        Json *o = at(a, i);
        if (w->failed)
            break;
        if (!is(o, "levelId", id(l)))
            continue;
        StairParts s = {.w = w, .o = o, .base = num(l, "elevation")};
        stair_layout(plan(), o, stair_part, &s);
        close_flight(&s);
        if (!w->failed) {
            RailList rails = {0};
            stair_rails(plan(), o, &rails);
            export_rail(w, &s.parts, o, rails, s.base, false);
            free(rails.runs);
        }
        finish_stair(w, parts, &s);
    }
}
static void export_finish(Writer *w, int ref, Json *o, const char *slot);
static void export_decks(Writer *w, Refs *parts, Json *l, const Faces *rooms) {
    if (!include_part(w, "decks"))
        return;
    Json *a = get(plan(), "decks");
    double base = num(l, "elevation");
    for (int i = -rooms->n; i < count(a) && !w->failed; i++) {
        bool platform = i < 0;
        int room = platform ? rooms->n + i : -1;
        Json *o = platform ? rooms->room[room].tag : at(a, i);
        if (platform ? !is_platform(plan(), o) : (!is(o, "levelId", id(l)) || count(get(o, "pts")) < 3))
            continue;
        Deck d = walking_deck(plan(), o, rooms, room);
        if (d.n < 3 || d.limited) {
            if (d.limited)
                w->failed = true;
            free_deck(&d);
            continue;
        }
        const char *name = d.patio ? "Patio" : d.porch ? "Porch" : "Deck";
        double depth = d.slab ? d.thickness : 1 + d.joist_depth;
        int pl = local(w, w->floor, v(0, 0), d.top - base - depth, v(1, 0));
        const char *type = platform ? (d.porch ? "Porch Room" : "Deck Room") : name;
        int ref = product(w, "IFCSLAB", id(o), text(o, platform ? "ifcPlatformGuid" : "ifcGuid"), name, type,
                          pl, prism(w, d.outline, d.n, depth, 0, d.slab ? IS_FLOOR : IS_DECK), id(o));
        fputs(",.FLOOR.);\n", w->file);
        append_ref(parts, ref);
        write_design(w, ref, d.cfg, deck_design);
        export_finish(w, ref, o, d.surface_slot);
        w->decks++;
        export_rail(w, parts, o, d.rails, base, true);
        StairParts s = {.w = w, .o = o, .base = base, .length = 11, .deck = true};
        double previous = d.top;
        for (int j = 0; j < d.used && !w->failed; j++) {
            DeckPart *t = d.parts + j;
            if (t->type != DK_STEP && t->type != DK_STEP_BLOCK)
                continue;
            if (s.flight.n && fabs(t->z - previous) < .01)
                continue;
            double z = t->z - base;
            double heights[] = {z, z, z, z};
            V *q = t->q;
            V ring[4];
            memcpy(ring, q, sizeof ring);
            if (t->type == DK_STEP && j + 1 < d.used && d.parts[j + 1].type == DK_STEP &&
                fabs(d.parts[j + 1].z - t->z) < .01) {
                V *other = d.parts[j + 1].q;
                V shift = sub(other[0], q[0]);
                for (int k = 0; k < 4; k++)
                    if (dot(sub(q[k], mul(add(q[0], q[2]), .5)), shift) > 0)
                        ring[k] = other[k];
            }
            int item = prism_brep(w, ring, 4, heights, 1, NULL, 0, IS_DECK);
            if (item) {
                s.step = fabs(t->z - previous);
                previous = t->z;
                append_ref(&s.flight, item);
            }
        }
        finish_stair(w, parts, &s);
        free_deck(&d);
    }
}
static int concrete_prism(Writer *w, int profile, double height) {
    int item =
        entity(w, "IFCEXTRUDEDAREASOLID", "#%d,#%d,#%d,%.10f", profile, w->origin, w->vertical, height * M);
    style_item(w, item, IS_FLOOR);
    return shape(w, (Refs){&item, 1}, 0);
}
static int concrete_body(Writer *w, const V *outer, int n, Refs holes, double height) {
    int ring = line(w, outer, n, true);
    int profile;
    if (holes.n) {
        profile = begin_entity(w, "IFCARBITRARYPROFILEDEFWITHVOIDS");
        fprintf(w->file, ".AREA.,$,#%d,", ring);
        write_refs(w->file, holes);
        fputs(");\n", w->file);
    } else {
        profile = entity(w, "IFCARBITRARYCLOSEDPROFILEDEF", ".AREA.,$,#%d", ring);
    }
    return concrete_prism(w, profile, height);
}
static void export_finish(Writer *w, int ref, Json *o, const char *slot) {
    const char *mat = surface_override(plan(), o, slot);
    if (*mat) {
        int field = value_property(w, "Finish", "IFCLABEL", mat);
        properties(w, ref, "O3HD_Surface", (Refs){&field, 1});
    }
}
static void export_slab(Writer *w, Refs *parts, Json *slab) {
    Json *outline0 = get(slab, "pts"), *edge = get(slab, "footing");
    int n = count(outline0);
    if (flag(slab, "hole") || n < 3)
        return;
    if (n > 2048) {
        w->failed = true;
        return;
    }
    double depth = clamp(number(slab, "thickness", 4), .01, 12000), z = num(slab, "top") - depth;
    V *q = resize(NULL, (size_t)(n * 2 + 2048) * sizeof(V)), *outer = q + n, *inner = outer + n;
    EACH (outline0, i)
        q[i] = xy(at(outline0, i));
    Refs holes = {0};
    Json *cuts = slab_cuts(plan(), slab);
    EACH (cuts, i) {
        Json *ring = at(cuts, i);
        EACH (ring, j)
            inner[j] = xy(at(ring, j));
        append_ref(&holes, line(w, inner, count(ring), true));
    }
    drop(cuts);
    int body = concrete_body(w, q, n, holes, depth);
    free(holes.items);
    int pl = local(w, w->floor, v(0, 0), z, v(1, 0));
    int ref =
        product(w, "IFCSLAB", id(slab), text(slab, "ifcGuid"), "Concrete slab", "Slab", pl, body, id(slab));
    fputs(",.BASESLAB.);\n", w->file);
    append_ref(parts, ref);
    w->slabs++;
    export_finish(w, ref, slab, "surface");
    write_design(w, ref, slab, slab_design);
    double width = num(edge, "width"), extra = num(edge, "depth") - depth, offset = num(edge, "offset");
    if (width > 0 && extra > .001) {
        if (!offset_ring(q, n, -offset, outer))
            memcpy(outer, q, (size_t)n * sizeof(V));
        int cut = offset_ring(q, n, width - offset, inner) ? line(w, inner, n, true) : 0;
        int footing = concrete_body(w, outer, n, (Refs){&cut, cut ? 1 : 0}, extra);
        int base = local(w, pl, v(0, 0), -extra, v(1, 0));
        int item = product(w, "IFCFOOTING", id(slab), NULL, "Thickened edge", "Slab edge", base, footing, NULL);
        fputs(",.STRIP_FOOTING.);\n", w->file);
        Refs elements = {0};
        append_ref(&elements, item);
        group(w, ref, &elements, false);
    }
    free(q);
}
static void export_foundations(Writer *w, Refs *parts, Json *l) {
    if (!include_part(w, "foundations"))
        return;
    Json *slabs = get(plan(), "slabs"), *piers = get(plan(), "piers");
    EACH (slabs, i) {
        Json *o = at(slabs, i);
        if (w->failed)
            return;
        if (is(o, "levelId", id(l)))
            export_slab(w, parts, o);
    }
    EACH (piers, i) {
        Json *o = at(piers, i);
        if (w->failed)
            return;
        if (!is(o, "levelId", id(l)))
            continue;
        bool square = is(o, "shape", "square");
        double height = clamp(number(o, "height", square ? 8 : 24), .01, 12000),
               width = clamp(number(o, "width", square ? 24 : 12), .1, 12000);
        int pl = local(w, w->floor, xy(o), num(o, "top") - height, rotate(v(1, 0), num(o, "rotation")));
        int profile = square
                          ? entity(w, "IFCRECTANGLEPROFILEDEF", ".AREA.,$,$,%.10f,%.10f", width * M, width * M)
                          : entity(w, "IFCCIRCLEPROFILEDEF", ".AREA.,$,$,%.10f", width * M * .5);
        int ref = product(w, "IFCFOOTING", id(o), text(o, "ifcGuid"), square ? "Square pad" : "Round pier",
                          NULL, pl, concrete_prism(w, profile, height), id(o));
        fputs(",.PAD_FOOTING.);\n", w->file);
        append_ref(parts, ref);
        w->piers++;
        export_finish(w, ref, o, "body");
    }
}
static void export_parts(Writer *w, Refs *parts, Json *l) {
    Json *beams = get(plan(), "beams"), *items = get(plan(), "objects");
    EACH (beams, i) {
        Json *o = at(beams, i);
        if (w->failed)
            return;
        if (!is(o, "levelId", id(l)))
            continue;
        double width = num(o, "width"), h = num(o, "depth"), len = length(vec(o));
        if (width <= 0 || h <= 0 || len <= 0)
            continue;
        int pl = local(w, w->floor, pt(o, "a"), number(o, "top", num(l, "height")) - h, unit(vec(o)));
        int ref = product(w, "IFCBEAM", id(o), text(o, "ifcGuid"), "Beam", NULL, pl,
                          box(w, 0, len, width, h, IS_EQUIPMENT), id(o));
        fputs(",.BEAM.);\n", w->file);
        append_ref(parts, ref);
    }
    if (!include_part(w, "objects"))
        return;
    EACH (items, i) {
        Json *o = at(items, i);
        if (w->failed)
            return;
        if (!is(o, "levelId", id(l)))
            continue;
        double width = num(o, "width"), d = num(o, "depth"), h = num(o, "height");
        if (width <= 0 || d <= 0 || h <= 0)
            continue;
        Json *def = definition(app.lib, o);
        const char *category = text(def, "category"),
                   *name = *text(o, "label") ? text(o, "label") : text(def, "name");
        const ObjectClass *cls = object_class(category, *text(def, "name") ? text(def, "name") : name);
        if (SAME(cls->entity, "IFCGEOGRAPHICELEMENT"))
            continue;
        Style kind = !strncmp(cls->entity, "IFCFURN", 7) ? IS_OBJECT
                     : SAME(cls->entity, "IFCSANITARYTERMINAL") || SAME(cls->entity, "IFCLIGHTFIXTURE")
                         ? IS_FIXTURE
                         : IS_EQUIPMENT;
        int pl = local(w, w->floor, xy(o), num(o, "elevation"), rotate(v(1, 0), num(o, "rotation")));
        int ref = product(w, cls->entity, id(o), text(o, "ifcGuid"), *name ? name : "Object", category, pl,
                          box(w, -width / 2, width, d, h, kind), text(o, "catalogId"));
        if (cls->kind)
            fprintf(w->file, ",.%s.", cls->kind);
        fputs(");\n", w->file);
        append_ref(parts, ref);
        w->objects++;
    }
}

typedef struct {
    V3 *points;
    int *indices;
    int n, faces, limit;
} Tessellation;
static Tessellation tessellation(int n, int faces) {
    return (Tessellation){.points = resize(NULL, (size_t)n * sizeof(V3)),
                          .indices = resize(NULL, (size_t)faces * 3 * sizeof(int)),
                          .limit = faces};
}
static void tess_face(Tessellation *t, int a, int b, int c) {
    if (t->faces >= t->limit)
        return;
    int *tri = t->indices + 3 * t->faces++;
    tri[0] = a + 1;
    tri[1] = b + 1;
    tri[2] = c + 1;
}
static int faceset(Writer *w, Tessellation t, bool closed, Style kind) {
    int item = 0;
    if (_ftelli64(w->file) > LIMIT)
        w->failed = true;
    if (t.faces && !w->failed) {
        FILE *f = w->file;
        int vertex = begin_entity(w, "IFCCARTESIANPOINTLIST3D");
        fputc('(', f);
        for (int i = 0; i < t.n; i++) {
            V3 p = t.points[i];
            fprintf(f, "%s(%.10f,%.10f,%.10f)", i ? "," : "", p.x * M, p.y * M, p.z * M);
        }
        fputs("));\n", f);
        item = begin_entity(w, "IFCTRIANGULATEDFACESET");
        fprintf(f, "#%d,$,.%c.,(", vertex, closed ? 'T' : 'F');
        for (int i = 0; i < t.faces; i++) {
            int *tri = t.indices + 3 * i;
            fprintf(f, "%s(%d,%d,%d)", i ? "," : "", tri[0], tri[1], tri[2]);
        }
        fputs("),$);\n", f);
        style_item(w, item, kind);
    }
    free(t.points);
    free(t.indices);
    return item;
}
static int ground_mesh(Writer *w, TerrainField *field) {
    if (!field || count(field->perimeter) < 3 || !field->box.valid)
        return 0;
    V size = sub(field->box.hi, field->box.lo);
    double cell = fmax(24, fmax(size.x, size.y) / 72);
    int nx = (int)clamp(ceil(size.x / cell), 1, 72), ny = (int)clamp(ceil(size.y / cell), 1, 72);
    int n = (nx + 1) * (ny + 1);
    Tessellation t = tessellation(n, nx * ny * 2);
    int *vertex = resize(NULL, (size_t)n * sizeof(int));
    for (int i = 0; i < n; i++)
        vertex[i] = -1;
    for (int j = 0; j < ny; j++)
        for (int i = 0; i < nx; i++) {
            int a = j * (nx + 1) + i;
            int grid[2][3] = {{a, a + nx + 2, a + 1}, {a, a + nx + 1, a + nx + 2}};
            for (int k = 0; k < 2; k++) {
                V q[3], mid = {0};
                for (int b = 0; b < 3; b++) {
                    int index = grid[k][b];
                    q[b] = add(field->box.lo, v(fmin(size.x, cell * (index % (nx + 1))),
                                                fmin(size.y, cell * (index / (nx + 1)))));
                    mid = add(mid, q[b]);
                }
                if (!terrain_inside(field, mul(mid, 1. / 3)))
                    continue;
                for (int b = 0; b < 3; b++) {
                    int index = grid[k][b];
                    if (vertex[index] < 0) {
                        vertex[index] = t.n;
                        t.points[t.n++] = (V3){q[b].x, -q[b].y, site_height(field, q[b], 0)};
                    }
                }
                tess_face(&t, vertex[grid[k][0]], vertex[grid[k][1]], vertex[grid[k][2]]);
            }
        }
    free(vertex);
    return faceset(w, t, false, IS_GROUND);
}
static int site_shape_ifc(Writer *w, TerrainField *field) {
    int reps[2], n = 0;
    int terrain = ground_mesh(w, field);
    if (terrain)
        reps[n++] = representation(w, w->body_ctx, "Body", "Tessellation", (Refs){&terrain, 1});
    Json *lines = get(plan(), "propertyLines");
    Refs curves = {0};
    EACH (lines, i) {
        Json *o = at(lines, i), *pts = get(o, "pts");
        if (w->failed)
            break;
        if (count(pts) < 2 || count(pts) > MAX_POINTS)
            continue;
        V *q = resize(NULL, (size_t)count(pts) * sizeof(V));
        EACH (pts, j)
            q[j] = xy(at(pts, j));
        append_ref(&curves, line(w, q, count(pts), flag(o, "closed") && count(pts) >= 3));
        free(q);
    }
    if (curves.n) {
        reps[n++] = representation(w, w->footprint_ctx, "FootPrint", "Curve2D", curves);
        free(curves.items);
    }
    if (!n)
        return 0;
    int shape0 = begin_entity(w, "IFCPRODUCTDEFINITIONSHAPE");
    fputs("'Site',$,", w->file);
    write_refs(w->file, (Refs){reps, n});
    fputs(");\n", w->file);
    return shape0;
}

static int plant_crown(Writer *w, double rx, double ry, double height, bool tree, bool palm) {
    enum { SEG = 12, RINGS = 8 };
    double z = palm ? .86 : tree ? .625 : .5, rz = 1 - z;
    int bottom = 1 + (RINGS - 1) * SEG;
    Tessellation t = tessellation(bottom + 1, (RINGS - 1) * SEG * 2);
    t.points[t.n++] = (V3){0, 0, height};
    for (int k = 1; k < RINGS; k++) {
        double angle = k * PI / RINGS;
        for (int j = 0; j < SEG; j++) {
            double a = j * 2 * PI / SEG;
            int i = t.n, next = 1 + (k - 1) * SEG + (j + 1) % SEG;
            t.points[t.n++] =
                (V3){rx * sin(angle) * cos(a), ry * sin(angle) * sin(a), height * (z + rz * cos(angle))};
            if (k == 1)
                tess_face(&t, 0, i, next);
            if (k < RINGS - 1) {
                tess_face(&t, i, i + SEG, next + SEG);
                tess_face(&t, i, next + SEG, next);
            } else
                tess_face(&t, next, i, bottom);
        }
    }
    t.points[t.n++] = (V3){0, 0, height * (z - rz)};
    return faceset(w, t, true, IS_LEAVES);
}
static int plant_trunk(Writer *w, double radius, double height) {
    enum { SEG = 8 };
    Tessellation t = tessellation(SEG * 2, 4 * SEG - 4);
    for (int k = 0; k < 2; k++)
        for (int i = 0; i < SEG; i++) {
            double a = i * 2 * PI / SEG;
            t.points[t.n++] = (V3){radius * cos(a), radius * sin(a), k * height};
        }
    for (int i = 0; i < SEG; i++) {
        int next = (i + 1) % SEG;
        tess_face(&t, i, next, next + SEG);
        tess_face(&t, i, next + SEG, i + SEG);
        if (i && i < SEG - 1) {
            tess_face(&t, 0, next, i);
            tess_face(&t, SEG, i + SEG, next + SEG);
        }
    }
    return faceset(w, t, true, IS_TRUNK);
}

/* Clip convex ears in plan space, then drape both sides over the grade.
   Matching indices keep the perimeter closed on sloping driveways. */
static int paving_solid(Writer *w, Json *o, TerrainField *field, double grade) {
    Json *ring = site_polygon(o);
    int n = count(ring);
    if (n < 3 || n > MAX_POINTS) {
        drop(ring);
        return 0;
    }
    V *q = resize(NULL, (size_t)n * sizeof *q);
    n = 0;
    EACH (ring, i) {
        V p = xy(at(ring, i));
        if (!n || dist(q[n - 1], p) > .0001)
            q[n++] = p;
    }
    drop(ring);
    if (n > 2 && dist(q[0], q[n - 1]) < .0001)
        n--;
    if (n < 3) {
        free(q);
        return 0;
    }
    int *ix = resize(NULL, (size_t)n * sizeof(int));
    double depth = fmax(1, number(o, "thickness", 4));
    Tessellation t = tessellation(2 * n, 4 * n - 4);
    bool reverse = ring_area(q, n) > 0;
    t.n = 2 * n;
    for (int i = 0; i < n; i++) {
        int pos = reverse ? n - 1 - i : i;
        ix[i] = pos;
        V p = q[i];
        double z = paving_height(field, o, p, grade);
        t.points[i] = (V3){p.x, -p.y, z};
        t.points[i + n] = (V3){p.x, -p.y, z - depth};
    }
    for (int i = 0; i < n; i++) {
        int a = ix[i], b = ix[(i + 1) % n];
        tess_face(&t, a + n, b + n, b);
        tess_face(&t, a + n, b, a);
    }
    int left = n, i = 0, missed = 0, work = 0;
    while (left > 2 && missed < left && work < 24000000) {
        int a = ix[(i + left - 1) % left], b = ix[i], c = ix[(i + 1) % left];
        V x = q[a], y = q[b], z = q[c], ab = sub(y, x), bc = sub(z, y), ca = sub(x, z);
        bool valid = cross(ab, bc) < -1e-10;
        for (int j = 0; j < left && valid; j++) {
            int k = ix[j];
            work++;
            if (k == a || k == b || k == c)
                continue;
            V p = q[k];
            if (cross(ab, sub(p, x)) <= 1e-10 && cross(bc, sub(p, y)) <= 1e-10 && cross(ca, sub(p, z)) <= 1e-10)
                valid = false;
        }
        if (valid) {
            tess_face(&t, a, b, c);
            tess_face(&t, c + n, b + n, a + n);
            memmove(ix + i, ix + i + 1, (size_t)(left - i - 1) * sizeof(int));
            left--;
            missed = 0;
            i = (i + left - 1) % left;
        } else {
            missed++;
            i = (i + 1) % left;
        }
    }
    free(q);
    free(ix);
    if (left > 2)
        t.faces = 0;
    return faceset(w, t, true, IS_PAVING);
}
static void export_site(Writer *w, TerrainField *field) {
    Json *p = plan(), *site = get(app.lib.data, "site"), *paved = get(p, "paved"), *fences = get(p, "fences"),
         *items = get(p, "objects");
    double grade = grade_height(p);
    Refs parts = {0};
    V zero = {0}, east = v(1, 0);
    EACH (paved, i) {
        if (w->failed)
            break;
        Json *o = at(paved, i);
        int item = paving_solid(w, o, field, grade);
        if (!item)
            continue;
        const char *name = text(o, "label");
        if (!*name)
            name = text(get(get(site, "paved"), text(o, "kind")), "label");
        int pl = local(w, w->site_pl, zero, 0, east);
        int slab = product(w, "IFCSLAB", id(o), text(o, "ifcGuid"), *name ? name : "Paving", "PAVING", pl,
                           body_items(w, (Refs){&item, 1}, "Tessellation"), id(o));
        fputs(",.USERDEFINED.);\n", w->file);
        append_ref(&parts, slab);
        write_design(w, slab, o, paving_design);
        w->paving++;
    }
    EACH (fences, i) {
        if (w->failed)
            break;
        Json *o = at(fences, i);
        bool closed = flag(o, "closed");
        Json *path = site_path(o, closed);
        int n = count(path);
        Refs solids = {0};
        double h = number(o, "height", 72),
               thick = is(o, "style", "chain-link") || is(o, "style", "wrought-iron") ? 1 : 1.5;
        for (int k = 0; k < (closed ? n : n - 1) && !w->failed; k++) {
            V a = xy(at(path, k)), b = xy(at(path, (k + 1) % n));
            int panel = rail_solid(w, a, b, site_height(field, a, grade), site_height(field, b, grade), h,
                                   thick, IS_FENCE);
            if (panel)
                append_ref(&solids, panel);
        }
        drop(path);
        if (!solids.n)
            continue;
        const char *label0 = text(get(get(site, "styles"), text(o, "style")), "label");
        char name[256];
        format_utf8(name, sizeof name, "%.220s Fence", *label0 ? label0 : "Site");
        int pl = local(w, w->site_pl, zero, 0, east);
        int ref = product(w, "IFCRAILING", id(o), text(o, "ifcGuid"), name, "FENCE", pl,
                          body_items(w, solids, "Brep"), id(o));
        fputs(",.USERDEFINED.);\n", w->file);
        free(solids.items);
        append_ref(&parts, ref);
        write_design(w, ref, o, fence_design);
        w->fences++;
    }

    Json *site0 = site_floor(p);
    EACH (items, i) {
        if (w->failed)
            break;
        Json *o = at(items, i), *def = definition(app.lib, o);
        const char *category = text(def, "category");
        if (_strnicmp(category, "Plants", 6))
            continue;
        double width = num(o, "width"), d = num(o, "depth"), h = num(o, "height");
        if (width <= 0 || d <= 0 || h <= 0)
            continue;
        bool tree = has_term(category, "trees"), palm = has_term(category, "palm");
        Json *l = find_id(get(p, "levels"), text(o, "levelId"));
        bool ground = l == site0 && option(get(o, "props"), "followTerrain", true);
        double z = ground ? site_height(field, xy(o), grade) : num(l, "elevation") + num(o, "elevation");
        int list[2], n = 0;
        if (tree || palm)
            list[n++] = plant_trunk(w, fmax(1.5, fmin(width, d) * (palm ? .025 : .035)), h * (palm ? .8 : .45));
        list[n++] = plant_crown(w, width * .5, d * .5, h, tree, palm);
        int pl = local(w, w->site_pl, xy(o), z, rotate(east, num(o, "rotation")));
        const char *name = *text(o, "label") ? text(o, "label") : text(def, "name");
        int ref = product(w, "IFCGEOGRAPHICELEMENT", id(o), text(o, "ifcGuid"), name, category, pl,
                          body_items(w, (Refs){list, n}, "Tessellation"), text(o, "catalogId"));
        fputs(",.NOTDEFINED.);\n", w->file);
        append_ref(&parts, ref);
        w->plants++;
    }
    group(w, w->site, &parts, true);
}

static void ifc_header(Writer *w, const char *filename) {
    FILE *f = w->file;
    Json *o = w->options;
    SYSTEMTIME t;
    GetSystemTime(&t);
    const char *author = text(o, "author"), *org = text(o, "organization");
    fputs(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');\nFILE_NAME(",
        f);
    quoted(f, *filename ? filename : "House.ifc");
    fprintf(f, ",'%04u-%02u-%02uT%02u:%02u:%02u',(", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    if (*author)
        quoted(f, author);
    else
        fputs("''", f);
    fputs("),(", f);
    if (*org)
        quoted(f, org);
    else
        fputs("''", f);
    fputs("),'Open Architect 0.1.0','Open Architect','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n", f);
    int person = begin_entity(w, "IFCPERSON");
    fputs("$,$,", f);
    quoted(f, *author ? author : "Designer");
    fputs(",$,$,$,$,$);\n", f);
    int company = begin_entity(w, "IFCORGANIZATION");
    fputs("$,", f);
    quoted(f, *org ? org : "Unknown");
    fputs(",$,$,$);\n", f);
    int publisher = entity(w, "IFCORGANIZATION", "$,'Open Architect',$,$,$");
    int user = entity(w, "IFCPERSONANDORGANIZATION", "#%d,#%d,$", person, company);
    int tool = entity(w, "IFCAPPLICATION", "#%d,'0.1.0','Open Architect','OpenArchitect'", publisher);
    long long timestamp = (long long)time(NULL);
    w->history = entity(w, "IFCOWNERHISTORY", "#%d,#%d,$,.ADDED.,%lld,#%d,#%d,%lld", user, tool, timestamp,
                        user, tool, timestamp);
}
static int subcontext(Writer *w, const char *name, const char *view) {
    return entity(w, "IFCGEOMETRICREPRESENTATIONSUBCONTEXT", "'%s','Model',*,*,*,*,#%d,$,.%s.,$", name,
                  w->model, view);
}
static bool building_model(FILE *f, Json *o, const char *filename, wchar_t *summary) {
    Writer w = {.file = f, .seed = text(plan(), "ifcProjectId"), .options = o, .materials = node(OBJECT)};
    Json *levels = get(plan(), "levels"), *cfg = settings(plan());
    if (!*w.seed || strlen(w.seed) > 128)
        w.seed = "open-3d-house-designer";
    ifc_header(&w, filename);
    w.vertical = entity(&w, "IFCDIRECTION", "(0.,0.,1.)");
    V zero = v(0, 0), east = v(1, 0);
    w.origin = position(&w, zero, 0, east);
    double a = num(cfg, "northAngle") * PI / 180;
    int north = entity(&w, "IFCDIRECTION", "(%.12f,%.12f)", sin(a), cos(a));
    w.model = entity(&w, "IFCGEOMETRICREPRESENTATIONCONTEXT", "$,'Model',3,0.00001,#%d,#%d", w.origin, north);
    w.body_ctx = subcontext(&w, "Body", "MODEL_VIEW");
    w.axis_ctx = subcontext(&w, "Axis", "GRAPH_VIEW");
    w.footprint_ctx = subcontext(&w, "FootPrint", "PLAN_VIEW");
    int len = entity(&w, "IFCSIUNIT", "*,.LENGTHUNIT.,$,.METRE.");
    int area = entity(&w, "IFCSIUNIT", "*,.AREAUNIT.,$,.SQUARE_METRE.");
    int vol = entity(&w, "IFCSIUNIT", "*,.VOLUMEUNIT.,$,.CUBIC_METRE.");
    int rad = entity(&w, "IFCSIUNIT", "*,.PLANEANGLEUNIT.,$,.RADIAN.");
    int units0 = entity(&w, "IFCUNITASSIGNMENT", "(#%d,#%d,#%d,#%d)", len, area, vol, rad);
    char guid[23];
    const char *title = *text(o, "project") ? text(o, "project") : "House";
    int project = root(&w, "IFCPROJECT", "project", compress_project(w.seed, guid) ? guid : w.seed, title);
    fprintf(f, "$,$,$,(#%d),#%d);\n", w.model, units0);
    int system =
        value_property(&w, "PlanUnits", "IFCLABEL", is(plan(), "units", "metric") ? "metric" : "imperial");
    int data[] = {system, entity(&w, "IFCPROPERTYSINGLEVALUE", "'Grade',$,IFCLENGTHMEASURE(%.12f),$",
                                 number(cfg, "grade", grade_height(plan())) * M)};
    properties(&w, project, "O3HD_Plan", (Refs){data, COUNT(data)});
    w.site_pl = local(&w, 0, zero, 0, east);
    bool site = include_part(&w, "site");
    TerrainField *field = site ? terrain_field(plan()) : NULL;
    int shape0 = site ? site_shape_ifc(&w, field) : 0;
    w.site = root(&w, "IFCSITE", "site", NULL, *text(o, "siteName") ? text(o, "siteName") : "Site");
    fprintf(f, "$,#%d,", w.site_pl);
    if (shape0)
        fprintf(f, "#%d", shape0);
    else
        fputc('$', f);
    fputs(",$,.ELEMENT.,", f);
    compound_angle(f, cfg, "latitude", 90);
    fputc(',', f);
    compound_angle(f, cfg, "longitude", 180);
    fputs(",0.,$,$);\n", f);
    if (site && field)
        write_design(&w, w.site, get(plan(), "terrain"), terrain_design);
    int buildingpl = local(&w, w.site_pl, zero, 0, east);
    int building =
        root(&w, "IFCBUILDING", "building", NULL, *text(o, "buildingName") ? text(o, "buildingName") : title);
    fprintf(f, "$,#%d,$,$,.ELEMENT.,$,$,$);\n", buildingpl);
    Refs list = {0};
    append_ref(&list, w.site);
    group(&w, project, &list, false);
    append_ref(&list, building);
    group(&w, w.site, &list, false);
    EACH (levels, i) {
        Json *l = at(levels, i);
        w.level_index = i;
        double z = num(l, "elevation");
        w.floor = local(&w, buildingpl, zero, z, east);
        w.storey = root(&w, "IFCBUILDINGSTOREY", id(l), text(l, "ifcGuid"), text(l, "name"));
        fprintf(f, "$,#%d,$,$,.ELEMENT.,%.10f);\n", w.floor, z * M);
        Json *above = at(levels, i + 1);
        double gross = above ? num(above, "elevation") - z : num(l, "height") + num(l, "floorThickness");
        int quantities[] = {entity(&w, "IFCQUANTITYLENGTH", "'GrossHeight',$,$,%.10f,$", gross * M),
                            entity(&w, "IFCQUANTITYLENGTH", "'NetHeight',$,$,%.10f,$", num(l, "height") * M)};
        int qty = root(&w, "IFCELEMENTQUANTITY", id(l), NULL, "Qto_BuildingStoreyBaseQuantities");
        fputs("$,", f);
        write_refs(f, (Refs){quantities, COUNT(quantities)});
        fputs(");\n", f);
        root(&w, "IFCRELDEFINESBYPROPERTIES", id(l), NULL, NULL);
        fprintf(f, "(#%d),#%d);\n", w.storey, qty);
        append_ref(&list, w.storey);
        Refs parts = {0};
        Faces rooms = detect(plan(), id(l));
        export_walls(&w, &parts, l, &rooms);
        export_rooms(&w, &parts, l, &rooms);
        export_decks(&w, &parts, l, &rooms);
        free_faces(&rooms);
        export_foundations(&w, &parts, l);
        export_parts(&w, &parts, l);
        export_roofs(&w, &parts, l);
        export_stairs(&w, &parts, l);
        group(&w, w.storey, &parts, true);
        if (w.failed)
            break;
    }
    group(&w, building, &list, false);
    if (site && !w.failed)
        export_site(&w, field);
    terrain_free(field);
    export_assemblies(&w);
    free(w.ids.used);
    fputs("ENDSEC;\nEND-ISO-10303-21;\n", f);
    if (summary)
        swprintf(summary, 512,
                 L"IFC model saved.\n\nFloors %d    Walls %d    Doors %d    Windows %d    Rooms %d\n"
                 L"Roof planes %d    Stairs %d    Railings %d    Decks %d    Objects %d\n"
                 L"Paved areas %d    Fences %d    Plants %d\nConcrete slabs %d    Piers and pads %d",
                 count(levels), w.wall_count, w.doors, w.windows, w.spaces, w.roofs, w.stairs, w.railings,
                 w.decks, w.objects, w.paving, w.fences, w.plants, w.slabs, w.piers);
    return !w.failed && !ferror(f) && _ftelli64(f) >= 0 && _ftelli64(f) <= LIMIT;
}
bool write_ifc(FILE *f) {
    return building_model(f, NULL, "House.ifc", NULL);
}
bool save_ifc(const wchar_t *path, Json *options, wchar_t summary[512]) {
    FileOutput out;
    FILE *f = begin_output(&out, path);
    if (!f)
        return false;
    char filename[1024];
    const wchar_t *base = path;
    for (const wchar_t *c = path; *c; c++)
        if (*c == L'\\' || *c == L'/')
            base = c + 1;
    if (!WideCharToMultiByte(CP_UTF8, 0, base, -1, filename, COUNT(filename), NULL, NULL))
        filename[0] = 0;
    return end_output(&out, building_model(f, options, filename, summary));
}
bool export_ifc(void) {
    Json *o = node(OBJECT);
    wchar_t *path = file_buffer(), summary[512];
    export_filename(path, NULL, NULL, L"");
    char title[1024];
    if (!WideCharToMultiByte(CP_UTF8, 0, path, -1, title, COUNT(title), NULL, NULL))
        strcpy(title, "House");
    merge_fields(o, get(app.prefs, "ifc"));
    setstr(o, "project", title);
    const Setting fields[] = {{L"Project", "project", L"Project name", LABEL},
                              {L"Project", "author", L"Author", LABEL},
                              {L"Project", "organization", L"Organization", LABEL},
                              {L"Project", "_info", L"File format", READ_FIELD, 0, 0, 0, "IFC4 in meters"},
                              {L"Include", "spaces", L"Rooms, names and areas", CHECK_BOX, 1},
                              {L"Include", "slabs", L"Floor slabs under rooms", CHECK_BOX, 1},
                              {L"Include", "roofs", L"Roofs", CHECK_BOX, 1},
                              {L"Include", "stairs", L"Stairs, ramps and landings", CHECK_BOX, 1},
                              {L"Include", "decks", L"Decks, porches and patios", CHECK_BOX, 1},
                              {L"Include", "objects", L"Fixtures, cabinets, furniture", CHECK_BOX, 1},
                              {L"Include", "site", L"Terrain and site objects", CHECK_BOX, 1},
                              {L"Include", "foundations", L"Drawn slabs, piers and pads", CHECK_BOX, 1}};
    Inspector ui = {L"Export IFC", o, fields, COUNT(fields), app.main};
    bool ok = true;
    if (inspect_settings(&ui)) {
        Json *prefs = copy(o);
        unset(prefs, "project");
        put(app.prefs, "ifc", prefs);
        preferences_save();
        export_filename(path, text(o, "project"), NULL, L".ifc");
        if (select_file(path, true, L"ifc", L"IFC4 building (*.ifc)\0*.ifc\0")) {
            HCURSOR previous = SetCursor(LoadCursorW(NULL, IDC_WAIT));
            ok = save_ifc(path, o, summary);
            SetCursor(previous);
            if (ok)
                notice(summary);
        }
    }
    free(path);
    drop(o);
    return ok;
}

/* Index STEP values in place. A token spans its nested values, so callers can
   skip a representation they do not understand without walking its geometry. */
typedef struct {
    const char *raw;
    int len, span;
} Token;
typedef struct Item Item;
struct Item {
    int ref, index;
    Token type, *args;
    Item *level, *parent, *wall, *fill, *opening, *material, *instance_type;
    int associations;
    bool contained, consumed;
    Json *obj;
};
typedef struct {
    Item *set;
    int next;
} Association;
typedef struct {
    Item *items;
    Token *values;
    int n, used, budget;
    Association *links;
    int nlinks, header, schema, rejected, vertices;
    Item *project, *site, *application;
    Json *omissions;
    double scale, angle_scale;
    const char *next, *units;
    V shift;
    bool assumed;
} Step;
static bool eq(const Token *t, const char *s) {
    return t && (size_t)t->len == strlen(s) && !_strnicmp(t->raw, s, (size_t)t->len);
}
static bool isa(const Item *e, const char *s) {
    return e && eq(&e->type, s);
}
static const char *space(const char *p) {
    for (;;) {
        while (isspace((unsigned char)*p))
            p++;
        if (p[0] != '/' || p[1] != '*')
            return p;
        p = strstr(p + 2, "*/");
        if (!p)
            return "";
        p += 2;
    }
}
static const char *end_quote(const char *p) {
    while (*p) {
        if (*p++ == '\'') {
            if (*p != '\'')
                return p;
            p++;
        }
    }
    return NULL;
}
static bool scan_value(Step *s, int depth) {
    if (depth > 48 || s->used >= 3000000)
        return false;
    if (s->used % 8192 == 0)
        s->values = resize(s->values, ((size_t)s->used + 8192) * sizeof(Token));
    int start = s->used++;
    const char *p = space(s->next), *a = p;
    if (*p == '\'') {
        p = end_quote(p + 1);
        if (!p)
            return false;
    } else {
        while (*p && !isspace((unsigned char)*p) && !strchr("(),/;", *p))
            p++;
    }
    int len = (int)(p - a);
    p = space(p);
    if (*p == '(') {
        p = space(p + 1);
        if (*p != ')') {
            for (;;) {
                s->next = p;
                if (!scan_value(s, depth + 1))
                    return false;
                p = s->next;
                if (*p != ',')
                    break;
                p++;
            }
        }
        if (*p != ')')
            return false;
        p = space(p + 1);
    } else if (!len)
        return false;
    s->values[start] = (Token){a, len, s->used - start};
    s->next = p;
    return true;
}
static int by_ref(const void *a, const void *b) {
    return ((const Item *)a)->ref - ((const Item *)b)->ref;
}
static bool index_file(Step *s, const char *raw) {
    const char *p = space(raw);
    if (!_strnicmp(p, "\xEF\xBB\xBF", 3))
        p = space(p + 3);
    if (_strnicmp(p, "ISO-10303-21;", 13))
        return false;
    p += 13;
    s->header = s->schema = -1;
    for (;;) {
        p = space(p);
        if (!_strnicmp(p, "DATA;", 5)) {
            p += 5;
            break;
        }
        bool file = !_strnicmp(p, "FILE_NAME", 9);
        if (file || !_strnicmp(p, "FILE_SCHEMA", 11)) {
            s->next = space(p + (file ? 9 : 11));
            if (file)
                s->header = s->used;
            else
                s->schema = s->used;
            if (*s->next != '(' || !scan_value(s, 0) || *s->next != ';')
                return false;
            p = s->next + 1;
            continue;
        }
        while (*p && *p != ';') {
            if (*p == '\'') {
                p = end_quote(p + 1);
                if (!p)
                    return false;
            } else
                p = space(p + 1);
        }
        if (!*p)
            return false;
        p++;
    }
    for (;;) {
        p = space(p);
        if (!_strnicmp(p, "ENDSEC;", 7))
            break;
        if (*p != '#' || s->n >= MAX_ENTITIES)
            return false;
        char *end;
        long ref = strtol(p + 1, &end, 10);
        if (ref < 1 || ref >= INT_MAX)
            return false;
        p = space(end);
        if (*p != '=')
            return false;
        const char *a = space(p + 1);
        p = a;
        while (isalnum((unsigned char)*p) || *p == '_')
            p++;
        if (a == p) {
            // A complex STEP instance may combine unrelated entity declarations.
            if (*p != '(')
                return false;
            int depth = 1;
            for (p++; depth && *p;) {
                if (*p == '\'') {
                    p = end_quote(p + 1);
                    if (!p)
                        return false;
                } else {
                    if (*p == '(')
                        depth++;
                    if (*p == ')')
                        depth--;
                    if (depth > 48 || *p == ';')
                        return false;
                    p = space(p + 1);
                }
            }
            p = space(p);
            if (depth || *p != ';')
                return false;
            p++;
            continue;
        }
        Token type = {a, (int)(p - a), 1};
        s->next = space(p);
        int index = s->used;
        if (*s->next != '(' || !scan_value(s, 0) || *s->next != ';')
            return false;
        p = s->next + 1;
        if (s->n % 4096 == 0)
            s->items = resize(s->items, ((size_t)s->n + 4096) * sizeof(Item));
        s->items[s->n++] = (Item){.ref = (int)ref, .index = index, .type = type};
    }
    if (!s->n)
        return false;
    qsort(s->items, (size_t)s->n, sizeof(Item), by_ref);
    for (int i = 0; i < s->n; i++) {
        if (i && s->items[i].ref == s->items[i - 1].ref)
            return false;
        s->items[i].args = s->values + s->items[i].index;
    }
    return true;
}
#define VALUES(t, it) for (Token *it = (t) ? (t) + 1 : NULL; it && it < (t) + (t)->span; it += it->span)
static Token *nth(Token *list, int index) {
    VALUES (list, it)
        if (!index--)
            return it;
    return NULL;
}
static Token *arg(Item *e, int index) {
    return e ? nth(e->args, index) : NULL;
}
static double real(Token *t) {
    if (!t || t->len > 64)
        return 0;
    if (t->span > 1)
        return real(nth(t, 0));
    char buf[65];
    memcpy(buf, t->raw, (size_t)t->len);
    buf[t->len] = 0;
    char *end;
    double x = strtod(buf, &end);
    return *end || !isfinite(x) || fabs(x) > 1e12 ? 0 : x;
}
static Item *lookup(Step *s, Token *t) {
    if (!t || t->len < 2 || t->len > 11 || *t->raw != '#' || s->budget <= 0)
        return NULL;
    s->budget--;
    int64_t id0 = 0;
    for (int i = 1; i < t->len; i++) {
        if (!isdigit((unsigned char)t->raw[i]))
            return NULL;
        id0 = 10 * id0 + t->raw[i] - '0';
    }
    if (id0 <= 0 || id0 >= INT_MAX)
        return NULL;
    Item key = {.ref = (int)id0};
    return bsearch(&key, s->items, (size_t)s->n, sizeof(Item), by_ref);
}
static Item *link_to(Step *s, Item *e, int index) {
    return lookup(s, arg(e, index));
}
static int hex_value(const char *p, int n) {
    int value = 0;
    for (int i = 0; i < n; i++) {
        int c = toupper((unsigned char)p[i]);
        if (!isxdigit(c))
            return -1;
        value = value * 16 + (c <= '9' ? c - '0' : c - 'A' + 10);
    }
    return value;
}
static void label(Token *t, char out[1024]) {
    memset(out, 0, 1024);
    if (!t || t->len < 2 || *t->raw != '\'')
        return;
    const char *p = t->raw + 1, *end = t->raw + t->len - 1;
    int n = 0;
    while (p < end && n < 1018) {
        if (*p == '\\' && end - p >= 4 && p[1] == 'P' && p[3] == '\\') {
            p += 4;
        } else if (*p == '\\' && ((end - p >= 5 && p[1] == 'X' && p[2] == '\\') ||
                                  (end - p >= 4 && p[1] == 'S' && p[2] == '\\'))) {
            int c = p[1] == 'X' ? hex_value(p + 3, 2) : 128 + (unsigned char)p[3];
            p += p[1] == 'X' ? 5 : 4;
            if (c <= 0 || c > 255)
                return;
            wchar_t ch = (wchar_t)c;
            n += WideCharToMultiByte(CP_UTF8, 0, &ch, 1, out + n, 1023 - n, NULL, NULL);
        } else if (*p == '\\' && end - p >= 4 && p[1] == 'X' && (p[2] == '2' || p[2] == '4') && p[3] == '\\') {
            int digits = (p[2] - '0') * 2;
            p += 4;
            while (end - p >= digits && strncmp(p, "\\X0\\", 4)) {
                if (digits == 8 && (p[0] != '0' || p[1] != '0'))
                    return;
                int u = hex_value(p, digits);
                if (u <= 0 || u > 0x10ffff || n >= 1018)
                    return;
                p += digits;
                wchar_t pair[2] = {(wchar_t)u, 0};
                int size = 1;
                if (u > 0xffff) {
                    pair[0] = (wchar_t)(0xd800 + ((u - 65536) >> 10));
                    pair[1] = (wchar_t)(0xdc00 + (u & 1023));
                    size = 2;
                } else if (u >= 0xd800 && u <= 0xdbff && digits == 4 && end - p >= 4) {
                    pair[1] = (wchar_t)hex_value(p, 4);
                    size = 2;
                    p += 4;
                }
                n += WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, pair, size, out + n, 1023 - n, NULL,
                                         NULL);
            }
            if (end - p < 4 || strncmp(p, "\\X0\\", 4))
                return;
            p += 4;
        } else {
            if ((*p == '\'' || *p == '\\') && p + 1 < end && p[1] == *p)
                p++;
            out[n++] = *p++;
        }
    }
    out[n] = 0;
    if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, out, -1, NULL, 0))
        out[0] = 0;
}
static void read_id(Json *obj, Item *e, const char *key) {
    char guid[1024];
    label(arg(e, 0), guid);
    if (guid_valid(guid))
        setstr(obj, key, guid);
}

static Token *unpack(Token *t) {
    return t && t->span > 1 ? nth(t, 0) : t;
}
static Token *specification(Step *s, Item *e, const char *set, const char *key) {
    for (int pass = 0; e && pass < 2; pass++, e = e->instance_type) {
        for (int i = e->associations; i && s->budget > 0; i = s->links[i - 1].next) {
            s->budget--;
            Item *properties0 = s->links[i - 1].set;
            bool quantity = isa(properties0, "IFCELEMENTQUANTITY");
            if (set && !eq(arg(properties0, 2), set))
                continue;
            Token *items = arg(properties0, quantity ? 5 : 4);
            VALUES (items, t) {
                if (!s->budget)
                    return NULL;
                Item *property0 = lookup(s, t);
                if (eq(arg(property0, 0), key) && (quantity || isa(property0, "IFCPROPERTYSINGLEVALUE")))
                    return arg(property0, quantity ? 3 : 2);
            }
        }
    }
    return NULL;
}
static double unit_factor(Step *s, Item *e, bool angle, int depth) {
    if (depth > 4 || !eq(arg(e, 1), angle ? ".PLANEANGLEUNIT." : ".LENGTHUNIT."))
        return 0;
    if (isa(e, "IFCSIUNIT") && eq(arg(e, 3), angle ? ".RADIAN." : ".METRE.")) {
        static const struct {
            const char *prefix;
            double factor;
        } prefixes[] = {{"$", 1},       {".MILLI.", .001}, {".CENTI.", .01},
                        {".DECI.", .1}, {".KILO.", 1000},  {".MICRO.", .000001},
                        {".DECA.", 10}, {".HECTO.", 100},  {".NANO.", 1e-9}};
        for (int i = 0; i < COUNT(prefixes); i++)
            if (eq(arg(e, 2), prefixes[i].prefix))
                return prefixes[i].factor;
    }
    if (isa(e, "IFCCONVERSIONBASEDUNIT") || isa(e, "IFCCONVERSIONBASEDUNITWITHOFFSET")) {
        Item *factor = link_to(s, e, 3);
        double x = real(arg(factor, 0)) * unit_factor(s, link_to(s, factor, 1), angle, depth + 1);
        if (x > 0)
            return x;
        char name[1024];
        label(arg(e, 2), name);
        if (angle) {
            if (has_term(name, "degree") || !_stricmp(name, "deg"))
                return PI / 180;
            if (has_term(name, "gradian") || !_stricmp(name, "gon"))
                return PI / 200;
            return 0;
        }
        if (has_term(name, "feet|foot") || !_stricmp(name, "ft"))
            return 12 * M;
        if (has_term(name, "inch"))
            return M;
    }
    return 0;
}
static void read_angle(Json *cfg, const char *key, Token *angles, double limit) {
    if (!nth(angles, 2))
        return;
    double d = real(nth(angles, 0)), m = real(nth(angles, 1)), sec = real(nth(angles, 2)),
           fraction = real(nth(angles, 3));
    double x = fabs(d) + (fabs(m) + (fabs(sec) + fabs(fraction) * 1e-6) / 60) / 60;
    if (x <= limit && fabs(m) < 60 && fabs(sec) < 60 && fabs(fraction) < 1e6)
        setnum(cfg, key, d < 0 || m < 0 || sec < 0 || fraction < 0 ? -x : x);
}
static Item *container_of(Item *e) {
    for (int i = 0; e && i < 32; i++, e = e->parent) {
        if (e->level)
            return e->level;
        if (isa(e, "IFCBUILDINGSTOREY"))
            return e;
    }
    return NULL;
}
static bool relationships(Step *s, Json *p) {
    Item *units0 = NULL, *context = NULL, *u = NULL, *angle = NULL;
    Json *cfg = ensure(p, "settings", OBJECT);
    for (int i = 0; i < s->n; i++) {
        Item *e = s->items + i;
        if (isa(e, "IFCPROJECT") && !s->project) {
            s->project = e;
            char guid[1024];
            label(arg(e, 0), guid);
            expand_project(p, guid);
            Item *a = link_to(s, e, 8);
            if (a)
                units0 = a;
        } else if (isa(e, "IFCUNITASSIGNMENT") && !units0)
            units0 = e;
        else if (isa(e, "IFCAPPLICATION") && !s->application)
            s->application = e;
        else if (isa(e, "IFCSITE") && !s->site)
            s->site = e;
        else if (isa(e, "IFCGEOMETRICREPRESENTATIONCONTEXT") && (!context || eq(arg(e, 1), "'Model'")))
            context = e;
        else if (isa(e, "IFCRELVOIDSELEMENT")) {
            Item *opening = link_to(s, e, 5);
            if (opening)
                opening->wall = link_to(s, e, 4);
        } else if (isa(e, "IFCRELFILLSELEMENT")) {
            Item *opening = link_to(s, e, 4), *fill = link_to(s, e, 5);
            if (opening)
                opening->fill = fill;
            if (fill)
                fill->opening = opening;
        } else {
            bool contained = isa(e, "IFCRELCONTAINEDINSPATIALSTRUCTURE"),
                 aggregate = isa(e, "IFCRELAGGREGATES") || isa(e, "IFCRELNESTS"),
                 bytype = isa(e, "IFCRELDEFINESBYTYPE"), mat = isa(e, "IFCRELASSOCIATESMATERIAL"),
                 props = isa(e, "IFCRELDEFINESBYPROPERTIES");
            if (!contained && !aggregate && !bytype && !mat && !props)
                continue;
            Item *parent = link_to(s, e, aggregate ? 4 : 5);
            if (!parent)
                continue;
            Token *list = arg(e, aggregate ? 5 : 4);
            VALUES (list, t) {
                Item *obj = lookup(s, t);
                if (!s->budget)
                    return false;
                if (!obj || obj == parent)
                    continue;
                if (mat)
                    obj->material = parent;
                else if (bytype)
                    obj->instance_type = parent;
                else if (props) {
                    if (s->nlinks >= MAX_ENTITIES)
                        return false;
                    if (s->nlinks % 1024 == 0)
                        s->links = resize(s->links, ((size_t)s->nlinks + 1024) * sizeof *s->links);
                    s->links[s->nlinks] = (Association){parent, obj->associations};
                    obj->associations = ++s->nlinks;
                } else {
                    if (aggregate || !obj->parent)
                        obj->parent = parent;
                    if (isa(parent, "IFCBUILDINGSTOREY"))
                        obj->level = parent;
                    obj->contained |= contained;
                }
            }
        }
    }
    for (int i = 0; i < s->n; i++) {
        Item *e = s->items + i;
        if (e->parent && !e->level)
            e->level = container_of(e);
    }
    Token *units = arg(units0, 0);
    VALUES (units, t) {
        Item *entry = lookup(s, t);
        if (!u && eq(arg(entry, 1), ".LENGTHUNIT."))
            u = entry;
        if (!angle && eq(arg(entry, 1), ".PLANEANGLEUNIT."))
            angle = entry;
    }
    if (!u || !units0) {
        for (int i = 0; i < s->n; i++) {
            Item *entry = s->items + i;
            if (eq(arg(entry, 1), ".LENGTHUNIT.") && (!u || !isa(entry, "IFCSIUNIT")))
                u = entry;
            if (!units0 && eq(arg(entry, 1), ".PLANEANGLEUNIT.") && (!angle || !isa(entry, "IFCSIUNIT")))
                angle = entry;
        }
    }
    s->angle_scale = unit_factor(s, angle, true, 0);
    if (s->angle_scale > 1000 || !isfinite(s->angle_scale))
        s->angle_scale = 0;
    s->assumed = !u;
    double m = u ? unit_factor(s, u, false, 0) : 1;
    s->scale = m / M;
    if (s->scale <= 0 || s->scale >= 1e6)
        return false;
    s->units = fabs(m - 1) < 1e-9        ? "metres"
               : fabs(m - .001) < 1e-9   ? "millimetres"
               : fabs(m - .01) < 1e-9    ? "centimetres"
               : fabs(m - M) < 1e-9      ? "inches"
               : fabs(m - 12 * M) < 1e-9 ? "feet"
                                         : "custom length units";
    Token *marked = unpack(specification(s, s->project, NULL, "'PlanUnits'"));
    setstr(p, "units",
           eq(marked, "'imperial'") ||
                   (!eq(marked, "'metric'") && (SAME(s->units, "feet") || SAME(s->units, "inches")))
               ? "imperial"
               : "metric");
    Token *grade = specification(s, s->project, "'O3HD_Plan'", "'Grade'");
    if (eq(grade, "IFCLENGTHMEASURE") && fabs(real(grade) * s->scale) < 1e6)
        setnum(cfg, "grade", real(grade) * s->scale);
    read_angle(cfg, "latitude", arg(s->site, 9), 90);
    read_angle(cfg, "longitude", arg(s->site, 10), 180);
    Token *north = arg(link_to(s, context, 5), 0);
    double x = real(nth(north, 0)), y = real(nth(north, 1));
    if (hypot(x, y) > .0001)
        setnum(cfg, "northAngle", atan2(x, y) * 180 / PI);
    return s->budget > 0;
}

typedef struct {
    V3 start, x, y, z;
} Frame;
static const Frame identity = {{0, 0, 0}, {1, 0, 0}, {0, 1, 0}, {0, 0, 1}};
static V flat(V3 q) {
    return v(q.x, -q.y);
}
static V3 vector_at(Frame f, V3 q) {
    return plus(plus(times(f.x, q.x), times(f.y, q.y)), times(f.z, q.z));
}
static V3 transform(Frame f, V3 q) {
    return plus(f.start, vector_at(f, q));
}
static V3 coords(Token *list, double scale) {
    return (V3){real(nth(list, 0)) * scale, real(nth(list, 1)) * scale, real(nth(list, 2)) * scale};
}
static V3 direction(Item *e, V3 fallback) {
    return isa(e, "IFCDIRECTION") ? normalized(coords(arg(e, 0), 1)) : fallback;
}
static bool axes(Step *s, Frame *parent, Item *e) {
    bool two = isa(e, "IFCAXIS2PLACEMENT2D");
    if (!two && !isa(e, "IFCAXIS2PLACEMENT3D"))
        return false;
    Item *loc = link_to(s, e, 0);
    if (!isa(loc, "IFCCARTESIANPOINT"))
        return false;
    V3 start = coords(arg(loc, 0), s->scale);
    V3 z = two ? identity.z : direction(link_to(s, e, 1), identity.z);
    V3 x = direction(link_to(s, e, two ? 1 : 2), identity.x);
    V3 y = normalized(normal3(z, x));
    if (hypot(y.x, y.y) + fabs(y.z) < .1)
        return false;
    x = normal3(y, z);
    *parent =
        (Frame){transform(*parent, start), vector_at(*parent, x), vector_at(*parent, y), vector_at(*parent, z)};
    return true;
}
static bool placement(Step *s, Frame *parent, Item *e, int depth) {
    if (!e || !isa(e, "IFCLOCALPLACEMENT") || depth > 48)
        return false;
    if (!eq(arg(e, 0), "$") && !placement(s, parent, link_to(s, e, 0), depth + 1))
        return false;
    return axes(s, parent, link_to(s, e, 1));
}

static Frame compose_frame(Frame f, Frame d) {
    return (Frame){transform(f, d.start), vector_at(f, d.x), vector_at(f, d.y), vector_at(f, d.z)};
}
static bool mapping(Step *s, Frame *f, Item *op) {
    bool two = isa(op, "IFCCARTESIANTRANSFORMATIONOPERATOR2D") ||
               isa(op, "IFCCARTESIANTRANSFORMATIONOPERATOR2DNONUNIFORM");
    if (!two && !isa(op, "IFCCARTESIANTRANSFORMATIONOPERATOR3D") &&
        !isa(op, "IFCCARTESIANTRANSFORMATIONOPERATOR3DNONUNIFORM"))
        return false;
    V3 x = direction(link_to(s, op, 0), identity.x);
    V3 z = two ? identity.z : direction(link_to(s, op, 4), identity.z);
    V3 y = direction(link_to(s, op, 1), normalized(normal3(z, x)));
    double a = eq(arg(op, 3), "$") ? 1 : real(arg(op, 3)), b = real(arg(op, two ? 4 : 5)),
           c = two ? 1 : real(arg(op, 6));
    if (!b)
        b = a;
    if (!c)
        c = a;
    if (a <= 0 || b <= 0 || c <= 0 || fmax(a, fmax(b, c)) > 1e6)
        return false;
    V3 origin = coords(arg(link_to(s, op, 2), 0), s->scale);
    *f = compose_frame(*f, (Frame){origin, times(x, a), times(y, b), times(z, c)});
    return true;
}
static bool valid_coord(V3 p) {
    return isfinite(p.x + p.y + p.z) && fabs(p.x) < 1e9 && fabs(p.y) < 1e9 && fabs(p.z) < 1e8;
}
typedef struct {
    V3 *points;
    int n;
    bool failed;
} Curve;
static void curve_point(Step *s, Curve *out, V3 q) {
    if (out->failed)
        return;
    if (!s->budget || !valid_coord(q)) {
        out->failed = true;
        return;
    }
    s->budget--;
    if (out->n) {
        V3 d = plus(q, times(out->points[out->n - 1], -1));
        if (dot3(d, d) < 1e-12)
            return;
    }
    if (out->n >= MAX_POINTS) {
        out->failed = true;
        return;
    }
    if (!(out->n % 128))
        out->points = resize(out->points, ((size_t)out->n + 128) * sizeof(V3));
    out->points[out->n++] = q;
}
static void reverse_curve(Curve *out, int start) {
    for (int j = out->n - 1; j > start; start++, j--) {
        V3 p = out->points[j];
        out->points[j] = out->points[start];
        out->points[start] = p;
    }
}
static void index_curve(Step *s, Item *e, Frame f, Curve *out) {
    Token *list = arg(link_to(s, e, 0), 0);
    V3 *points = NULL;
    int n = 0;
    VALUES (list, t) {
        if (!s->budget || n >= MAX_POINTS || !nth(t, 1)) {
            out->failed = true;
            break;
        }
        s->budget--;
        if (!(n % 128))
            points = resize(points, ((size_t)n + 128) * sizeof(V3));
        points[n++] = coords(t, s->scale);
    }
    Token *segments = arg(e, 1);
    if (!nth(segments, 0)) {
        for (int i = 0; i < n; i++)
            curve_point(s, out, transform(f, points[i]));
    } else {
        VALUES (segments, t) {
            if (!s->budget || out->failed)
                break;
            s->budget--;
            Token *seq = nth(t, 0);
            bool arc = eq(t, "IFCARCINDEX");
            V3 a[3];
            int k = 0;
            VALUES (seq, j) {
                double pos = real(j);
                if (pos < 1 || pos > n || floor(pos) != pos) {
                    out->failed = true;
                    break;
                }
                if (arc && k < 3)
                    a[k++] = points[(int)pos - 1];
                else if (!arc)
                    curve_point(s, out, transform(f, points[(int)pos - 1]));
                if (out->failed)
                    break;
            }
            if (arc && k == 3) {
                V center;
                double sweep;
                if (!arc_geometry(flat(a[0]), flat(a[1]), flat(a[2]), &center, &sweep)) {
                    for (int i = 0; i < 3; i++)
                        curve_point(s, out, transform(f, a[i]));
                } else {
                    V radial = sub(flat(a[0]), center);
                    int steps = (int)clamp(ceil(fabs(sweep) * 12 / PI), 2, 48);
                    for (int i = 0; i <= steps; i++) {
                        double fraction = (double)i / steps;
                        V q = add(center, rotate(radial, sweep * fraction));
                        curve_point(s, out,
                                    transform(f, (V3){q.x, -q.y, a[0].z + (a[2].z - a[0].z) * fraction}));
                    }
                }
            } else if (arc)
                out->failed = true;
        }
    }
    free(points);
}
static void ellipse_points(Step *s, Curve *out, Frame f, double x, double y, double a, double sweep) {
    if (x <= 0 || y <= 0)
        return;
    int steps = (int)clamp(ceil(fabs(sweep) * 12 / PI), 2, 96);
    for (int i = 0; i <= steps && !out->failed; i++) {
        double angle = a + sweep * i / steps;
        curve_point(s, out, transform(f, (V3){cos(angle) * x, sin(angle) * y, 0}));
    }
}
static void curve_items(Step *s, Item *e, Frame f, Curve *out, int depth) {
    if (!e || out->failed)
        return;
    if (depth > 10 || !s->budget) {
        out->failed = true;
        return;
    }
    s->budget--;
    if (isa(e, "IFCPOLYLINE") || isa(e, "IFCPOLYLOOP")) {
        Token *list = arg(e, 0);
        VALUES (list, t) {
            if (!s->budget || out->failed)
                break;
            Item *point0 = lookup(s, t);
            if (!isa(point0, "IFCCARTESIANPOINT") || !nth(arg(point0, 0), 1)) {
                out->failed = true;
                break;
            }
            curve_point(s, out, transform(f, coords(arg(point0, 0), s->scale)));
        }
    } else if (isa(e, "IFCINDEXEDPOLYCURVE"))
        index_curve(s, e, f, out);
    else if (isa(e, "IFCCOMPOSITECURVE") || isa(e, "IFCCOMPOSITECURVEONSURFACE")) {
        Token *list = arg(e, 0);
        VALUES (list, t) {
            if (!s->budget || out->failed)
                break;
            Item *part = lookup(s, t);
            Curve segment = {0};
            curve_items(s, link_to(s, part, 2), f, &segment, depth + 1);
            if (eq(arg(part, 1), ".F."))
                reverse_curve(&segment, 0);
            if (segment.failed || segment.n < 2)
                out->failed = true;
            for (int i = 0; i < segment.n && !out->failed; i++)
                curve_point(s, out, segment.points[i]);
            free(segment.points);
        }
    } else {
        bool trimmed = isa(e, "IFCTRIMMEDCURVE");
        Item *basis = trimmed ? link_to(s, e, 0) : e;
        double param[2] = {0, 2 * PI};
        bool has[2] = {false, false}, numbered[2] = {false, false};
        V3 p[2] = {0};
        if (trimmed) {
            for (int i = 0; i < 2; i++) {
                Token *trim = arg(e, 1 + i);
                VALUES (trim, t) {
                    if (!s->budget)
                        return;
                    s->budget--;
                    Item *pt0 = lookup(s, t);
                    if (isa(pt0, "IFCCARTESIANPOINT")) {
                        p[i] = coords(arg(pt0, 0), s->scale);
                        has[i] = true;
                    } else if (unpack(t) && unpack(t)->len && strchr("+-0123456789.", *unpack(t)->raw)) {
                        param[i] = real(t);
                        numbered[i] = true;
                    }
                }
            }
        }
        if (isa(basis, "IFCCIRCLE") || isa(basis, "IFCELLIPSE")) {
            Frame pos = identity;
            if (!axes(s, &pos, link_to(s, basis, 0)))
                return;
            double rx = real(arg(basis, 1)) * s->scale,
                   ry = isa(basis, "IFCELLIPSE") ? real(arg(basis, 2)) * s->scale : rx;
            if (rx <= 0 || ry <= 0)
                return;
            // Only numeric trims use the file's plane-angle unit. Endpoints
            // converted with atan2 are already in radians, even in a mixed pair.
            double factor = s->angle_scale;
            if (!factor)
                factor = fabs(param[1] - param[0]) > 2 * PI + 1e-6 ? PI / 180 : 1;
            for (int i = 0; trimmed && i < 2; i++) {
                if (has[i] && (!numbered[i] || eq(arg(e, 4), ".CARTESIAN."))) {
                    V3 d = plus(p[i], times(pos.start, -1));
                    param[i] = atan2(dot3(d, pos.y) / ry, dot3(d, pos.x) / rx);
                } else if (numbered[i])
                    param[i] *= factor;
                else {
                    out->failed = true;
                    return;
                }
            }
            double sign = trimmed && eq(arg(e, 3), ".F.") ? -1 : 1;
            double sweep = fmod((param[1] - param[0]) * sign, 2 * PI);
            if (sweep < 1e-9)
                sweep += 2 * PI;
            ellipse_points(s, out, compose_frame(f, pos), rx, ry, param[0], sweep * sign);
        } else if (trimmed) {
            if (isa(basis, "IFCLINE")) {
                V3 origin = coords(arg(link_to(s, basis, 0), 0), s->scale);
                Item *b = link_to(s, basis, 1);
                V3 vector = times(direction(link_to(s, b, 0), identity.x), real(arg(b, 1)) * s->scale);
                for (int i = 0; i < 2; i++) {
                    if (!has[i] && numbered[i]) {
                        p[i] = plus(origin, times(vector, param[i]));
                        has[i] = true;
                    }
                }
            }
            if (has[0] && has[1]) {
                curve_point(s, out, transform(f, p[0]));
                curve_point(s, out, transform(f, p[1]));
            } else
                curve_items(s, basis, f, out, depth + 1);
        }
    }
}
static int curve(Step *s, Item *e, Frame f, V *points) {
    Curve out = {0};
    curve_items(s, e, f, &out, 0);
    int n = 0;
    if (!out.failed) {
        for (int i = 0; i < out.n; i++) {
            V q = flat(out.points[i]);
            if (!n || dist(q, points[n - 1]) > 1e-6)
                points[n++] = q;
        }
    }
    free(out.points);
    if (n > 2 && dist(points[0], points[n - 1]) < 1e-5)
        n--;
    return n;
}

static void profile_points(Step *s, Item *profile, Frame f, Curve *out, int depth) {
    if (!profile || depth > 8 || out->failed || !s->budget)
        return;
    s->budget--;
    if (isa(profile, "IFCDERIVEDPROFILEDEF") || isa(profile, "IFCMIRROREDPROFILEDEF")) {
        if (mapping(s, &f, link_to(s, profile, 3)))
            profile_points(s, link_to(s, profile, 2), f, out, depth + 1);
    } else if (isa(profile, "IFCCOMPOSITEPROFILEDEF")) {
        Token *list = arg(profile, 2);
        VALUES (list, t) {
            if (!s->budget || out->failed)
                break;
            profile_points(s, lookup(s, t), f, out, depth + 1);
        }
    } else if (isa(profile, "IFCARBITRARYCLOSEDPROFILEDEF") ||
               isa(profile, "IFCARBITRARYPROFILEDEFWITHVOIDS")) {
        curve_items(s, link_to(s, profile, 2), f, out, 0);
    } else {
        if (!eq(arg(profile, 2), "$") && !axes(s, &f, link_to(s, profile, 2)))
            return;
        double x = real(arg(profile, 3)) * s->scale, y = real(arg(profile, 4)) * s->scale;
        if (isa(profile, "IFCCIRCLEPROFILEDEF") || isa(profile, "IFCCIRCLEHOLLOWPROFILEDEF") ||
            isa(profile, "IFCELLIPSEPROFILEDEF")) {
            ellipse_points(s, out, f, x, isa(profile, "IFCELLIPSEPROFILEDEF") ? y : x, 0, 2 * PI);
            return;
        }
        if (isa(profile, "IFCLSHAPEPROFILEDEF") || isa(profile, "IFCUSHAPEPROFILEDEF") ||
            isa(profile, "IFCCSHAPEPROFILEDEF") || isa(profile, "IFCZSHAPEPROFILEDEF") ||
            isa(profile, "IFCTSHAPEPROFILEDEF")) {
            double w = y;
            y = x;
            if (w > 0)
                x = w;
        } else if (!isa(profile, "IFCRECTANGLEPROFILEDEF") && !isa(profile, "IFCROUNDEDRECTANGLEPROFILEDEF") &&
                   !isa(profile, "IFCRECTANGLEHOLLOWPROFILEDEF") && !isa(profile, "IFCISHAPEPROFILEDEF") &&
                   !isa(profile, "IFCASYMMETRICISHAPEPROFILEDEF"))
            return;
        if (x <= 0 || y <= 0 || x > 1e7 || y > 1e7)
            return;
        for (int i = 0; i < 4; i++)
            curve_point(s, out,
                        transform(f, (V3){(i == 1 || i == 2 ? .5 : -.5) * x, (i >= 2 ? .5 : -.5) * y, 0}));
    }
}
static int by_point(const void *a, const void *b) {
    V u = *(const V *)a, w = *(const V *)b;
    return u.x < w.x ? -1 : u.x > w.x ? 1 : (u.y > w.y) - (u.y < w.y);
}
static int convex_outline(V *points, int n) {
    if (n < 3)
        return n;
    qsort(points, (size_t)n, sizeof(V), by_point);
    V *h = resize(NULL, ((size_t)n * 2 + 2) * sizeof(V));
    int size = 0;
    for (int side = 0; side < 2; side++) {
        int start = size;
        for (int i = 0; i < n; i++) {
            V p = points[side ? n - 1 - i : i];
            if (size > start && dist(h[size - 1], p) < 1e-6)
                continue;
            while (size >= start + 2 && cross(sub(h[size - 1], h[size - 2]), sub(p, h[size - 1])) <= 1e-9)
                size--;
            h[size++] = p;
        }
        if (size > start)
            size--;
    }
    if (size < 1)
        size = 1;
    if (size > n)
        size = n;
    memcpy(points, h, (size_t)size * sizeof(V));
    free(h);
    return size;
}
static Token *shape_reps(Step *s, Item *e) {
    Item *q = link_to(s, e, 6);
    return arg(q, 2);
}
static Item *geometry(Step *s, Item *e, const char *name) {
    Token *list = shape_reps(s, e);
    VALUES (list, t) {
        if (!s->budget)
            break;
        Item *rep = lookup(s, t);
        if (eq(arg(rep, 1), name))
            return lookup(s, nth(arg(rep, 3), 0));
    }
    return NULL;
}
typedef struct {
    Frame f, body;
    V *points;
    int n;
    double height;
    Token *holes;
    bool profile, curved;
} Geometry;
/* The original exporter also writes sloped slabs as a faceted solid with
   vertical edges. Only accept a pair of parallel, matching plan outlines. */
static bool faceted_slab(Step *s, Item *solid0, Geometry *g) {
    Token *faces = arg(link_to(s, solid0, 0), 0);
    V3 *points = resize(NULL, 2 * MAX_POINTS * sizeof(V3));
    V3 normals[2] = {0};
    Token *rings[2] = {0};
    int found = 0, counts[2] = {0};
    bool valid = false;
    VALUES (faces, t) {
        if (!s->budget)
            goto done;
        Item *face = lookup(s, t);
        Token *bounds0 = arg(face, 0);
        Item *border = NULL;
        VALUES (bounds0, bound) {
            Item *b0 = lookup(s, bound);
            if (!s->budget)
                goto done;
            if (!border || isa(b0, "IFCFACEOUTERBOUND"))
                border = b0;
            if (isa(border, "IFCFACEOUTERBOUND"))
                break;
        }
        Item *loop = link_to(s, border, 0);
        if (!isa(loop, "IFCPOLYLOOP"))
            goto done;
        Token *list = arg(loop, 0);
        int n = 0;
        V3 *ring = points + found * MAX_POINTS;
        VALUES (list, p) {
            Item *point0 = lookup(s, p);
            if (n >= MAX_POINTS || !isa(point0, "IFCCARTESIANPOINT"))
                goto done;
            V3 a = transform(g->f, coords(arg(point0, 0), s->scale));
            if (fabs(a.x) > 1e7 || fabs(a.y) > 1e7 || fabs(a.z) > 1e7)
                goto done;
            ring[n++] = a;
        }
        if (n < 3)
            goto done;
        V3 normal = {0};
        for (int k = 0; k < n; k++)
            normal = plus(normal, normal3(ring[k], ring[(k + 1) % n]));
        normal = normalized(normal);
        if (fabs(normal.z) < 1e-6)
            continue;
        if (found == 2)
            goto done;
        normals[found] = normal.z > 0 ? normal : times(normal, -1);
        rings[found] = bounds0;
        counts[found++] = n;
        if (found == 2)
            break;
    }
    if (found != 2 || counts[0] != counts[1] || dot3(normals[0], normals[1]) < .99999)
        goto done;
    V3 *a = points, *b = points + MAX_POINTS;
    int offset = -1, n = counts[0];
    for (int i = 0; i < n; i++)
        if (dist(flat(a[0]), flat(b[i])) < .001) {
            offset = i;
            break;
        }
    if (offset < 0)
        goto done;
    int step = dist(flat(a[1]), flat(b[(offset + 1) % n])) < .001 ? 1 : -1;
    double height = a[0].z - b[offset].z;
    if (fabs(height) < .01 || fabs(height) > 1e5)
        goto done;
    for (int k = 0; k < n; k++) {
        V3 other = b[(offset + n + k * step) % n];
        if (dist(flat(a[k]), flat(other)) > .001 || fabs(a[k].z - other.z - height) > .001)
            goto done;
        g->points[k] = flat(a[k]);
    }
    if (ring_area(g->points, n) < 0)
        for (int i = 1; i < (n + 1) / 2; i++) {
            V q = g->points[i];
            g->points[i] = g->points[n - i];
            g->points[n - i] = q;
        }
    g->body.start = height > 0 ? b[offset] : a[0];
    g->body.z = normals[0];
    g->holes = rings[height > 0 ? 0 : 1];
    g->profile = true;
    g->n = n;
    g->height = fabs(height);
    valid = true;
done:
    free(points);
    return valid;
}

/* Keep an actual outline for a single upright extrusion. For a mesh, a mapped
   product with several solids, or a tilted solid, retain its projected hull and
   vertical extrema. Large repeated meshes only need a box in the product axes. */
typedef struct {
    Geometry *g;
    V u;
    Bounds box;
    double bottom, top;
    int total;
    bool failed;
} Body;
static void body_point(Step *s, Body *b, V3 a) {
    if (b->failed)
        return;
    if (!s->budget || !valid_coord(a)) {
        b->failed = true;
        return;
    }
    s->budget--;
    if (!b->total)
        b->top = b->bottom = a.z;
    else {
        b->bottom = fmin(a.z, b->bottom);
        b->top = fmax(a.z, b->top);
    }
    V q = flat(a);
    include(&b->box, v(dot(q, b->u), cross(b->u, q)));
    if (b->total < MAX_POINTS)
        b->g->points[b->total] = q;
    b->total++;
}
static void sweep_shape(Step *s, Item *e, Frame f, Body *b) {
    if (!eq(arg(e, 1), "$") && !axes(s, &f, link_to(s, e, 1)))
        return;
    Item *profile = link_to(s, e, 0);
    Curve ring = {0};
    profile_points(s, profile, identity, &ring, 0);
    if (ring.failed || ring.n < 3) {
        free(ring.points);
        return;
    }
    if (ring.n > 3 && dist(flat(ring.points[0]), flat(ring.points[ring.n - 1])) < 1e-6)
        ring.n--;
    if (isa(e, "IFCREVOLVEDAREASOLID")) {
        Item *op = link_to(s, e, 2);
        V3 pivot = coords(arg(link_to(s, op, 0), 0), s->scale);
        V3 axis = direction(link_to(s, op, 1), identity.z);
        double angle = real(arg(e, 3));
        if (s->angle_scale)
            angle *= s->angle_scale;
        else if (fabs(angle) > 2 * PI + 1e-6)
            angle *= PI / 180;
        for (int i = 0; i < ring.n && !b->failed; i++) {
            V3 p = plus(ring.points[i], times(pivot, -1));
            V3 h = times(axis, dot3(p, axis)), d = plus(p, times(h, -1)), y = normal3(axis, d);
            for (int j = 0; j <= 24; j++) {
                double a = angle * j / 24;
                body_point(s, b, transform(f, plus(plus(pivot, h), plus(times(d, cos(a)), times(y, sin(a))))));
            }
        }
        free(ring.points);
        return;
    }
    double len = real(arg(e, 3)) * s->scale;
    if (len <= 0 || len > 1e7) {
        free(ring.points);
        return;
    }
    V3 dir = times(vector_at(f, direction(link_to(s, e, 2), identity.z)), len);
    bool tapered = isa(e, "IFCEXTRUDEDAREASOLIDTAPERED");
    bool flatbase = !b->total && !tapered && fabs(f.x.z) < 1e-7 && fabs(f.y.z) < 1e-7 &&
                    hypot(dir.x, dir.y) < 1e-6 && fabs(dir.z) > .001 && !isa(profile, "IFCCOMPOSITEPROFILEDEF");
    for (int i = 0; i < ring.n && !b->failed; i++)
        body_point(s, b, transform(f, ring.points[i]));
    if (flatbase) {
        Geometry *g = b->g;
        g->profile = true;
        g->body = f;
        if (isa(profile, "IFCARBITRARYPROFILEDEFWITHVOIDS"))
            g->holes = arg(profile, 3);
        g->n = ring.n;
        b->top = fmax(b->top, b->top + dir.z);
        b->bottom = fmin(b->bottom, b->bottom + dir.z);
    } else {
        if (tapered) {
            free(ring.points);
            ring = (Curve){0};
            profile_points(s, link_to(s, e, 4), identity, &ring, 0);
        }
        for (int i = 0; i < ring.n && !b->failed; i++)
            body_point(s, b, plus(transform(f, ring.points[i]), dir));
    }
    free(ring.points);
}
static void body_item(Step *s, Item *e, Frame f, Body *b, int depth) {
    if (!e || b->failed || !s->budget || depth > 14)
        return;
    s->budget--;
    Token *parts = NULL;
    if (isa(e, "IFCEXTRUDEDAREASOLID") || isa(e, "IFCEXTRUDEDAREASOLIDTAPERED") ||
        isa(e, "IFCREVOLVEDAREASOLID")) {
        sweep_shape(s, e, f, b);
    } else if (isa(e, "IFCBOOLEANCLIPPINGRESULT") || isa(e, "IFCBOOLEANRESULT")) {
        body_item(s, link_to(s, e, 1), f, b, depth + 1);
        if (eq(arg(e, 0), ".UNION."))
            body_item(s, link_to(s, e, 2), f, b, depth + 1);
    } else if (isa(e, "IFCMAPPEDITEM")) {
        Item *src = link_to(s, e, 0);
        if (!isa(src, "IFCREPRESENTATIONMAP") || !mapping(s, &f, link_to(s, e, 1)))
            return;
        if (!eq(arg(src, 0), "$") && !axes(s, &f, link_to(s, src, 0)))
            return;
        parts = arg(link_to(s, src, 1), 3);
    } else if (isa(e, "IFCFACETEDBREP") || isa(e, "IFCFACETEDBREPWITHVOIDS") || isa(e, "IFCADVANCEDBREP") ||
               isa(e, "IFCADVANCEDBREPWITHVOIDS") || isa(e, "IFCCSGSOLID") || isa(e, "IFCFACEOUTERBOUND") ||
               isa(e, "IFCFACEBOUND") || isa(e, "IFCVERTEXPOINT")) {
        body_item(s, link_to(s, e, 0), f, b, depth + 1);
    } else if (isa(e, "IFCCLOSEDSHELL") || isa(e, "IFCOPENSHELL") || isa(e, "IFCCONNECTEDFACESET") ||
               isa(e, "IFCFACE") || isa(e, "IFCFACESURFACE") || isa(e, "IFCADVANCEDFACE") ||
               isa(e, "IFCEDGELOOP") || isa(e, "IFCPOLYLOOP") || isa(e, "IFCSHELLBASEDSURFACEMODEL") ||
               isa(e, "IFCFACEBASEDSURFACEMODEL") || isa(e, "IFCGEOMETRICSET") ||
               isa(e, "IFCGEOMETRICCURVESET") || isa(e, "IFCPOLYLINE")) {
        parts = arg(e, 0);
    } else if (isa(e, "IFCORIENTEDEDGE")) {
        body_item(s, link_to(s, e, 2), f, b, depth + 1);
    } else if (isa(e, "IFCEDGE") || isa(e, "IFCEDGECURVE")) {
        body_item(s, link_to(s, e, 0), f, b, depth + 1);
        body_item(s, link_to(s, e, 1), f, b, depth + 1);
    } else if (isa(e, "IFCCARTESIANPOINT")) {
        body_point(s, b, transform(f, coords(arg(e, 0), s->scale)));
    } else if (isa(e, "IFCTRIANGULATEDFACESET") || isa(e, "IFCPOLYGONALFACESET")) {
        Token *list = arg(link_to(s, e, 0), 0);
        VALUES (list, t) {
            if (b->failed || !s->budget)
                break;
            body_point(s, b, transform(f, coords(t, s->scale)));
        }
    } else if (isa(e, "IFCBOUNDINGBOX") || isa(e, "IFCBLOCK")) {
        if (isa(e, "IFCBLOCK")) {
            if (!axes(s, &f, link_to(s, e, 0)))
                return;
        } else
            f.start = transform(f, coords(arg(link_to(s, e, 0), 0), s->scale));
        double x = real(arg(e, 1)) * s->scale, y = real(arg(e, 2)) * s->scale, z = real(arg(e, 3)) * s->scale;
        for (int i = 0; i < 8; i++)
            body_point(s, b, transform(f, (V3){(i & 1) ? x : 0, (i & 2) ? y : 0, (i & 4) ? z : 0}));
    }
    VALUES (parts, t) {
        if (!s->budget || b->failed)
            break;
        body_item(s, lookup(s, t), f, b, depth + 1);
    }
}
static int rep_priority(Item *rep) {
    Token *name = arg(rep, 1);
    if (eq(name, "'Body'") || eq(name, "'Facetation'") || eq(name, "'Brep'") || eq(name, "'Mesh'") ||
        eq(name, "'Surface'"))
        return 0;
    if (eq(name, "'Box'"))
        return 1;
    if (eq(name, "'Axis'") || eq(name, "'FootPrint'") || eq(name, "'Plan'") || eq(name, "'Annotation'") ||
        eq(name, "'Profile'"))
        return -1;
    return 2;
}
static bool slab_type(Item *e) {
    return isa(e, "IFCSLAB") || isa(e, "IFCSLABSTANDARDCASE") || isa(e, "IFCSLABELEMENTEDCASE");
}
static bool pad_type(Item *e) {
    return (isa(e, "IFCFOOTING") && eq(arg(e, 8), ".PAD_FOOTING.")) || isa(e, "IFCPILE");
}
static bool read_geometry(Step *s, Item *e, Geometry *g, V *points) {
    *g = (Geometry){.f = identity, .points = points};
    if (!eq(arg(e, 5), "$") && !placement(s, &g->f, link_to(s, e, 5), 0))
        return false;
    if (!valid_coord(g->f.start))
        return false;
    g->f.start.x -= s->shift.x;
    g->f.start.y += s->shift.y;
    g->body = g->f;
    if (slab_type(e)) {
        Item *solid0 = geometry(s, e, "'Body'");
        if (isa(solid0, "IFCFACETEDBREP") && faceted_slab(s, solid0, g))
            return true;
    }
    Body b = {.g = g, .u = unit(flat(g->f.x))};
    if (length(b.u) < .5)
        b.u = v(1, 0);
    Token *reps = shape_reps(s, e);
    for (int pass = 0; pass < 3 && !b.total; pass++) {
        VALUES (reps, t) {
            if (!s->budget || b.failed)
                return false;
            Item *rep = lookup(s, t);
            if (rep_priority(rep) != pass)
                continue;
            Token *parts = arg(rep, 3);
            VALUES (parts, item) {
                if (!s->budget || b.failed)
                    return false;
                body_item(s, lookup(s, item), g->f, &b, 0);
            }
        }
    }
    if (b.failed || !s->budget)
        return false;
    if (!b.total)
        return true;
    if (!g->profile || g->n != b.total) {
        g->profile = false;
        g->holes = NULL;
        g->body = g->f;
        if (b.total > MAX_POINTS) {
            g->n = 4;
            for (int i = 0; i < 4; i++) {
                double x = (i == 1 || i == 2) ? b.box.hi.x : b.box.lo.x, y = i >= 2 ? b.box.hi.y : b.box.lo.y;
                points[i] = add(mul(b.u, x), mul(perp(b.u), y));
            }
        } else
            g->n = convex_outline(points, b.total);
    }
    g->height = b.top - b.bottom;
    g->body.start.z = b.bottom;
    return g->height <= 1e5;
}

typedef struct {
    Item *source;
    Json *data;
    double elevation, attribute, height, slab;
    bool has_placement;
} Floor;
static int by_height(const void *a, const void *b) {
    double d = ((const Floor *)a)->elevation - ((const Floor *)b)->elevation;
    return (d > 0) - (d < 0);
}
static bool wall_entity(Item *e);
static bool furnishing(Item *e);
static bool door_item(Item *e) {
    return isa(e, "IFCDOOR") || isa(e, "IFCDOORSTANDARDCASE");
}
static bool window_item(Item *e) {
    return isa(e, "IFCWINDOW") || isa(e, "IFCWINDOWSTANDARDCASE");
}
static int storeys(Step *s, Json *p, Floor *floors) {
    int n = 0, used = 0;
    bool distinct = false;
    for (int i = 0; i < s->n; i++) {
        Item *e = s->items + i;
        if (e->level && !e->level->consumed &&
            (wall_entity(e) || isa(e, "IFCSPACE") || door_item(e) || window_item(e) ||
             (furnishing(e) && !eq(arg(e, 6), "$")) || isa(e, "IFCSTAIR") || isa(e, "IFCRAMP") ||
             isa(e, "IFCROOF") || pad_type(e) ||
             (slab_type(e) && (!eq(arg(e, 4), "$") || eq(arg(e, 8), ".BASESLAB."))))) {
            e->level->consumed = true;
            used++;
        }
        if (!isa(e, "IFCBUILDINGSTOREY"))
            continue;
        if (n == 256)
            return 0;
        double z = real(arg(e, 9)) * s->scale;
        Frame f = identity;
        bool placed = placement(s, &f, link_to(s, e, 5), 0);
        if (!valid_coord(f.start) || fabs(z) > 1e8)
            return 0;
        if (n && fabs(f.start.z - floors[0].elevation) > .5)
            distinct = true;
        double h = real(specification(s, e, NULL, "'NetHeight'")) * s->scale;
        floors[n++] = (Floor){.source = e,
                              .elevation = f.start.z,
                              .attribute = z,
                              .height = h > 0 && h <= 1e5 ? h : 0,
                              .has_placement = placed};
    }
    if (!n)
        n++;
    for (int i = 0; i < n; i++) {
        Floor *l = floors + i;
        if (!l->has_placement || (!distinct && !eq(arg(l->source, 9), "$")))
            l->elevation = l->attribute;
    }
    qsort(floors, (size_t)n, sizeof(Floor), by_height);
    int kept = 0, base = 0;
    bool own = eq(arg(s->application, 2), "'Open Architect'") ||
               specification(s, s->project, "'O3HD_Plan'", "'PlanUnits'");
    for (int i = 0; i < n; i++) {
        Floor l = floors[i];
        if (!own && used && l.source && !l.source->consumed)
            continue;
        if (kept && l.elevation - floors[kept - 1].elevation < (own ? .01 : 12.0)) {
            if (l.source)
                l.source->obj = floors[kept - 1].data;
            continue;
        }
        l.data = create(p, "levels", NULL);
        char name[1024];
        label(arg(l.source, 2), name);
        if (!*name)
            label(arg(l.source, 7), name);
        if (!*name)
            snprintf(name, sizeof name, "Floor %d", kept + 1);
        setstr(l.data, "name", name);
        read_id(l.data, l.source, "ifcGuid");
        if (l.source)
            l.source->obj = l.data;
        if (kept && fabs(l.elevation) < fabs(floors[base].elevation) - 1e-6)
            base = kept;
        floors[kept++] = l;
    }
    for (int i = 0; i < kept; i++) {
        setstr(floors[i].data, "kind", i < base ? "basement" : "floor");
        setnum(floors[i].data, "elevation", floors[i].elevation - floors[base].elevation);
    }
    return kept;
}
static Floor *floor_of(Item *e, Floor *floors, int n, double z) {
    Floor *best = floors;
    for (int i = 0; i < n; i++) {
        if (e->level && (floors[i].source == e->level || floors[i].data == e->level->obj))
            return floors + i;
        if (floors[i].elevation <= z + 6)
            best = floors + i;
    }
    return best;
}
static int by_measure(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
static double common_measure(double *values, int n) {
    if (!n)
        return 0;
    qsort(values, (size_t)n, sizeof(double), by_measure);
    double value = 0;
    for (int i = 0, best = 0; i < n;) {
        int j = i + 1;
        while (j < n && fabs(values[j] - values[i]) < .001)
            j++;
        if (j - i > best) {
            best = j - i;
            value = values[i];
        }
        i = j;
    }
    return value;
}
static void heights(Json *p, Floor *floors, int n) {
    Json *walls = get(p, "walls"), *cfg = settings(p);
    double *values = resize(NULL, ((size_t)count(walls) + 1) * sizeof(double));
    for (int i = 0; i < n; i++) {
        Floor *l = floors + i;
        int k = 0;
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (is(w, "levelId", id(l->data)) && !is(w, "kind", "railing") && num(w, "height") > 6)
                values[k++] = num(w, "height");
        }
        double h = l->height > 0 ? l->height : common_measure(values, k);
        if (h < 1)
            h = 96;
        if (i + 1 < n) {
            double delta = l[1].elevation - l->elevation;
            if (delta > 1 && delta <= 1e5) {
                if (l->height > 0 && h <= delta)
                    l[1].slab = delta - h;
                else if (l[1].slab <= 0 || l[1].slab >= delta)
                    l[1].slab = h <= delta && delta - h <= 36 ? delta - h : fmin(12, delta * .12);
                h = delta - l[1].slab;
            }
        }
        setnum(l->data, "height", h);
        setnum(l->data, "floorThickness", l->slab > 0 || i ? l->slab : 12);
        if (is(l->data, "kind", "floor") && !get(cfg, "ceilingHeight"))
            setnum(cfg, "ceilingHeight", h);
    }
    restack(p);
    for (int i = 0; i < 2; i++) {
        int k = 0;
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (get(w, "_external") && flag(w, "_external") == !!i)
                values[k++] = num(w, "thickness");
        }
        double width = common_measure(values, k);
        if (width > 0)
            setnum(cfg, i ? "exteriorWallThickness" : "interiorWallThickness", width);
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (!get(w, "_external") || flag(w, "_external") != !!i)
                continue;
            if (*text(w, "typeId") && fabs(width - num(w, "thickness")) < .001)
                setstr(cfg, i ? "exteriorWallType" : "interiorWallType", text(w, "typeId"));
            unset(w, "_external");
        }
    }
    free(values);
}
typedef struct {
    V center, u;
    double width, depth;
} Extents;
static Extents extents(Geometry g, V u) {
    V side = perp(u);
    Bounds b = {0};
    for (int i = 0; i < g.n; i++)
        include(&b, v(dot(g.points[i], u), dot(g.points[i], side)));
    V c = mul(add(b.lo, b.hi), .5);
    return (Extents){add(mul(u, c.x), mul(side, c.y)), u, b.hi.x - b.lo.x, b.hi.y - b.lo.y};
}
static bool wall_entity(Item *e) {
    return isa(e, "IFCWALL") || isa(e, "IFCWALLSTANDARDCASE") || isa(e, "IFCWALLELEMENTEDCASE") ||
           (isa(e, "IFCRAILING") && !eq(arg(e, 8), ".HANDRAIL.") && !eq(arg(e, 4), "'Deck Rail'") &&
            !eq(arg(e, 4), "'FENCE'"));
}

static Json *read_control_points(Step *s, Token *list, bool survey) {
    Json *a = node(ARRAY);
    int size = survey ? 3 : 2, k = 0;
    double x[3] = {0};
    VALUES (list, t) {
        if (!s->budget || s->vertices > 100000 || !eq(t, "IFCLENGTHMEASURE")) {
            drop(a);
            return NULL;
        }
        s->budget--;
        x[k++] = real(t) * s->scale;
        if (k == size) {
            if (count(a) >= MAX_POINTS) {
                drop(a);
                return NULL;
            }
            V q = sub(v(x[0], x[1]), s->shift);
            if (fabs(q.x) > 1e7 || fabs(q.y) > 1e7 || fabs(x[2]) > 1e7) {
                drop(a);
                return NULL;
            }
            if (survey) {
                Json *sample = push(a, node(OBJECT));
                assign_entity_id(sample, "points");
                setpt(sample, "p", q);
                setnum(sample, "z", x[2]);
            } else
                push(a, point(q));
            k = 0;
            s->vertices++;
        }
    }
    if (k || !count(a)) {
        drop(a);
        return NULL;
    }
    return a;
}
static bool read_design(Step *s, Item *e, Json *o, Design spec) {
    char name[1024];
    for (int i = e->associations; i && s->budget > 0; i = s->links[i - 1].next) {
        s->budget--;
        Item *ps = s->links[i - 1].set;
        if (!isa(ps, "IFCPROPERTYSET"))
            continue;
        label(arg(ps, 2), name);
        if (!SAME(name, spec.name))
            continue;
        Token *values = arg(ps, 4);
        int n = 0;
        VALUES (values, t) {
            if (++n > 64 || !s->budget)
                break;
            Item *prop = lookup(s, t);
            label(arg(prop, 0), name);
            Token *data = arg(prop, 2);
            if (isa(prop, "IFCPROPERTYLISTVALUE")) {
                bool terrain = SAME(spec.name, terrain_design.name);
                bool survey = terrain && SAME(name, "Survey");
                bool path = SAME(name, "Path") &&
                            (SAME(spec.name, paving_design.name) || SAME(spec.name, fence_design.name));
                if ((terrain && SAME(name, "Perimeter")) || survey || path) {
                    Json *q = read_control_points(s, data, survey);
                    if (count(q) >= (survey ? 1 : path ? 2 : 3))
                        put(o, survey ? "points" : path ? "pts" : "perimeter", q);
                    else
                        drop(q);
                }
                continue;
            }
            if (!isa(prop, "IFCPROPERTYSINGLEVALUE"))
                continue;
            const char *fields = spec.fields;
            if (SAME(spec.name, paving_design.name) && SAME(name, "smooth"))
                strcpy(name, "spline");
            char key[64], kind;
            while ((kind = design_field(&fields, key)) != 0) {
                if (!SAME(name, key))
                    continue;
                Json *v0 = NULL;
                if ((kind == 'd' && eq(data, "IFCLENGTHMEASURE")) || (kind == 'r' && eq(data, "IFCREAL"))) {
                    double x = real(data) * (kind == 'd' ? s->scale : 1);
                    if (SAME(key, "x") || SAME(key, "baseA.x") || SAME(key, "baseB.x"))
                        x -= s->shift.x;
                    if (SAME(key, "y") || SAME(key, "baseA.y") || SAME(key, "baseB.y"))
                        x -= s->shift.y;
                    if (fabs(x) > 1e7)
                        break;
                    v0 = node(NUMBER);
                    v0->number = x;
                } else if (kind == 'b' && eq(data, "IFCBOOLEAN")) {
                    v0 = node(J_BOOL);
                    v0->number = eq(unpack(data), ".T.");
                } else if (kind == 's' && eq(data, "IFCLABEL")) {
                    char caption[1024];
                    label(unpack(data), caption);
                    v0 = string_value(caption);
                }
                if (v0)
                    assign_property(o, key, v0);
                break;
            }
        }
        return true;
    }
    return false;
}
static Json *read_layer(Step *s, Item *layer, int i, double width) {
    static const struct {
        const char *match, *id, *role;
    } rules[] = {{" air |cavity|air gap|airspace", "default", "air"},
                 {"brick", "brick-red", "cladding"},
                 {"stone|veneer", "stone-ledgestone", "cladding"},
                 {"stucco|render", "stucco-white", "cladding"},
                 {"siding|cladding|clapboard|weatherboard|shingle", "siding-lap-white", "cladding"},
                 {"gypsum|drywall|plasterboard|gyp|sheetrock|plaster", "drywall", "standard"},
                 {"insul|mineral wool|rockwool|rock wool|glass wool|glasswool|batt|eps|xps|polystyrene|foam",
                  "insulation", "standard"},
                 {"osb|oriented strand", "osb", "standard"},
                 {"plywood|sheathing", "plywood", "standard"},
                 {"membrane|wrap|vapor|vapour|barrier|tyvek", "house-wrap", "standard"},
                 {"stud|timber|wood|lumber|framing|softwood", "lumber-spf", "framing"},
                 {"cmu|concrete block|masonry|block", "block-concrete", "framing"},
                 {"concrete|cement", "concrete", "framing"}};
    char name[1024], material[1024], role[1024], key[2056];
    label(arg(link_to(s, layer, 0), 0), material);
    label(arg(layer, 3), name);
    label(arg(layer, 5), role);
    if (!*name) {
        if (*material)
            strcpy(name, material);
        else
            snprintf(name, sizeof name, "Layer %d", i + 1);
    }
    snprintf(key, sizeof key, " %s %s ", name, material);
    const char *mat = "default", *use = "standard";
    for (int j = 0; j < COUNT(rules); j++)
        if (has_term(key, rules[j].match)) {
            mat = rules[j].id;
            use = rules[j].role;
            break;
        }
    Json *lib = get(app.lib.data, "materials");
    if (*material)
        EACH (lib, j) {
            Json *m = at(lib, j);
            if (!_stricmp(text(m, "name"), material) && *id(m)) {
                mat = id(m);
                break;
            }
        }
    if (SAME(role, "framing") || SAME(role, "cladding") || SAME(role, "air") || SAME(role, "standard"))
        use = role;
    if (eq(arg(layer, 2), ".T."))
        use = "air";
    if (i && SAME(use, "cladding"))
        use = "standard";
    Json *l = node(OBJECT);
    setstr(l, "name", name);
    setstr(l, "material", mat);
    setstr(l, "role", use);
    setnum(l, "thickness", width);
    if (SAME(mat, "insulation"))
        setbool(l, "insulation", true);
    if (SAME(use, "framing") && SAME(mat, "lumber-spf")) {
        setstr(l, "stud", width > 4.5 ? "2x6" : "2x4");
        setnum(l, "spacing", 16);
    }
    return l;
}
static Json *read_assembly(Step *s, Json *p, Item *e, Item **usage, double *thickness) {
    Item *set = e->material;
    if (!set && e->instance_type)
        set = e->instance_type->material;
    if (isa(set, "IFCMATERIALLAYERSETUSAGE") || isa(set, "IFCMATERIALLAYERSETUSAGETAPERING")) {
        *usage = set;
        set = link_to(s, set, 0);
    }
    if (!set || !isa(set, "IFCMATERIALLAYERSET"))
        return NULL;
    if (set->obj) {
        *thickness = type_width(set->obj);
        return set->obj;
    }
    Token *list = arg(set, 0);
    double total = 0;
    Item *layers[128];
    int n = 0;
    VALUES (list, t) {
        if (!s->budget || n >= COUNT(layers))
            return NULL;
        Item *layer = lookup(s, t);
        if (!isa(layer, "IFCMATERIALLAYER") && !isa(layer, "IFCMATERIALLAYERWITHOFFSETS"))
            continue;
        double x = real(arg(layer, 1)) * s->scale;
        if (x < 0 || x > 2000)
            return NULL;
        layers[n++] = layer;
        total += x;
    }
    if (total < .01 || total > 2000)
        return NULL;
    *thickness = total;
    if (n < 2 || count(get(p, "wallTypes")) >= 1024 || s->vertices > 100000 - n)
        return NULL;
    s->vertices += n;
    char name[1024], key[64];
    label(arg(set, 1), name);
    if (!*name)
        snprintf(name, sizeof name, "Imported Wall %.0f mm", total * 25.4);
    Json *type = node(OBJECT), *stack = put(type, "layers", node(ARRAY));
    int main = -1, widest = 0;
    for (int i = 0; i < n; i++) {
        Item *layer = layers[i];
        Json *l = push(stack, read_layer(s, layer, i, real(arg(layer, 1)) * s->scale));
        if (main < 0 && is(l, "role", "framing"))
            main = i;
        if (num(l, "thickness") > num(at(stack, widest), "thickness"))
            widest = i;
    }
    if (main < 0) {
        main = widest;
        if (is(at(stack, main), "role", "standard"))
            setstr(at(stack, main), "role", "framing");
    }
    setnum(type, "main", main);
    setstr(type, "name", name);
    uint64_t stamp = json_stamp(0, type);
    snprintf(key, sizeof key, "ifc-%016llx", (unsigned long long)stamp);
    Json *types = get(p, "wallTypes"), *old = find_id(types, key);
    if (old) {
        drop(type);
        set->obj = old;
        return old;
    }
    setstr(type, "id", key);
    set->obj = push(types, type);
    return type;
}
static V long_direction(Geometry g) {
    if (g.n < 2)
        return v(1, 0);
    V *h = resize(NULL, (size_t)g.n * sizeof(V));
    memcpy(h, g.points, (size_t)g.n * sizeof(V));
    int n = convex_outline(h, g.n);
    double best = HUGE_VAL;
    V d = unit(sub(g.points[1], g.points[0]));
    // Minimise the bounding rectangle, retaining a stable direction for equal sides.
    for (int i = 0; i < n; i++) {
        V u = unit(sub(h[(i + 1) % n], h[i]));
        Extents b = extents(g, u);
        if (b.width * b.depth >= best - 1e-7)
            continue;
        best = b.width * b.depth;
        d = b.depth > b.width ? perp(u) : u;
    }
    free(h);
    if (dot(d, flat(g.f.x)) < -.000001 || (fabs(dot(d, flat(g.f.x))) < 1e-6 && dot(d, flat(g.f.y)) < 0))
        d = mul(d, -1);
    return d;
}
static void mid_span(Geometry g, V u, V *a, V *b) {
    Extents box0 = extents(g, u);
    double lo = HUGE_VAL, hi = -HUGE_VAL;
    if (g.profile)
        for (int i = 0; i < g.n; i++) {
            V first = sub(g.points[i], box0.center), last = sub(g.points[(i + 1) % g.n], box0.center);
            double x = cross(u, first), y = cross(u, last);
            if ((x > 1e-7 && y > 1e-7) || (x < -1e-7 && y < -1e-7) || fabs(x - y) < 1e-9)
                continue;
            double s0 = dot(add(first, mul(sub(last, first), x / (x - y))), u);
            lo = fmin(lo, s0);
            hi = fmax(hi, s0);
        }
    if (hi <= lo) {
        lo = -box0.width * .5;
        hi = box0.width * .5;
    }
    *a = add(box0.center, mul(u, lo));
    *b = add(box0.center, mul(u, hi));
}
static int wall_path(Step *s, Item *e, Geometry g, V *q) {
    Token *list = shape_reps(s, e);
    Curve path = {0};
    VALUES (list, t) {
        if (!s->budget)
            break;
        Item *rep = lookup(s, t);
        if (!eq(arg(rep, 1), "'Axis'"))
            continue;
        Token *parts = arg(rep, 3);
        VALUES (parts, part) {
            if (!s->budget || path.failed)
                break;
            curve_items(s, lookup(s, part), g.f, &path, 0);
        }
        break;
    }
    int n = 0;
    if (!path.failed)
        for (int i = 0; i < path.n; i++) {
            V a = flat(path.points[i]);
            if (!n || dist(q[n - 1], a) > 1e-5)
                q[n++] = a;
        }
    free(path.points);
    return n;
}
static bool import_wall(Step *s, Json *p, Item *e, Geometry g, Floor *floor0, V *axis) {
    int n = wall_path(s, e, g, axis);
    if (n < 2 && g.n < 2)
        return false;
    Item *usage = NULL;
    double total = 0;
    Json *type = read_assembly(s, p, e, &usage, &total);
    double sign = eq(arg(usage, 2), ".NEGATIVE.") ? -1 : 1;
    V a = n >= 2 ? axis[0] : g.points[0], b = n >= 2 ? axis[n - 1] : g.points[g.n - 1];
    V u = n >= 2 ? unit(sub(b, a)) : long_direction(g);
    bool bend = false;
    for (int i = 1; i < n - 1; i++)
        if (fabs(cross(u, sub(axis[i], a))) > .05) {
            bend = true;
            break;
        }
    double measured = 0, move = 0;
    V center = {0};
    double sweep = 0;
    bool arc = bend && arc_geometry(a, axis[n / 2], b, &center, &sweep);
    if (arc) {
        double radius = dist(center, a);
        for (int i = 1; i < n; i++)
            if (fabs(dist(center, axis[i]) - radius) > .05) {
                arc = false;
                break;
            }
        if (arc && g.n >= 3) {
            double min = HUGE_VAL, max = 0;
            for (int i = 0; i < g.n; i++) {
                double r = dist(center, g.points[i]);
                min = fmin(min, r);
                max = fmax(max, r);
            }
            if (max - min < radius)
                measured = max - min;
        }
    }
    if (!bend) {
        Extents box0 = extents(g, u);
        if (g.n >= 3 && box0.depth > .001) {
            measured = box0.depth;
            move = cross(u, sub(box0.center, a));
        } else if (usage && total > 0)
            move = (real(arg(usage, 3)) * s->scale + sign * total * .5) * dot(flat(g.f.y), perp(u));
        if (n >= 2 && (fabs(move) < .75 || g.n < 3)) {
            a = add(a, mul(perp(u), move));
            b = add(b, mul(perp(u), move));
        } else
            mid_span(g, u, &a, &b);
        if (dist(a, b) < 1)
            return false;
        n = 2;
        axis[0] = a;
        axis[1] = b;
    } else
        u = unit(sub(axis[1], axis[0]));
    bool use = total > 0 && (!measured || (total > measured * .5 && total < measured * 2));
    if (!use)
        type = NULL;
    double thickness = use ? total : measured > 0 ? measured : 6;
    if (thickness < .01 || thickness > 2000 || n > MAX_PRODUCTS - count(get(p, "walls")) + 1)
        return false;
    Token *ext = unpack(specification(s, e, "'Pset_WallCommon'", "'IsExternal'"));
    if (type && !get(type, "use") && (eq(ext, ".T.") || eq(ext, ".F.")))
        setstr(type, "use", eq(ext, ".T.") ? "exterior" : "interior");
    bool reverse = usage && dot(flat(g.f.y), perp(u)) * sign > 0;
    for (int i = 1; i < n; i++) {
        if (dist(axis[i - 1], axis[i]) < 1)
            continue;
        Json *obj = create(p, "walls", id(floor0->data));
        if (!e->obj) {
            e->obj = obj;
            read_id(obj, e, "ifcGuid");
        }
        setpt(obj, "a", axis[i - 1]);
        setpt(obj, "b", axis[i]);
        setnum(obj, "thickness", thickness);
        setnum(obj, "height", g.height > 0 ? g.height : floor0->height > 0 ? floor0->height : 96);
        if (type)
            setstr(obj, "typeId", id(type));
        if (reverse && type)
            setbool(obj, "reverseLayers", true);
        if (eq(ext, ".T.") || eq(ext, ".F."))
            setbool(obj, "_external", eq(ext, ".T."));
        if (isa(e, "IFCRAILING"))
            setstr(obj, "kind", "railing");
        read_design(s, e, obj, wall_design);
        if (is(obj, "kind", "deck-railing"))
            read_design(s, e, obj, deck_edge_design);
        if (arc) {
            Json *c = put(obj, "curve", node(OBJECT));
            char key[64];
            snprintf(key, sizeof key, "ifc-curve-%d", e->ref);
            setstr(c, "id", key);
            setnum(c, "cx", center.x);
            setnum(c, "cy", center.y);
            setnum(c, "r", dist(a, center));
            setnum(c, "facet", dist(axis[i - 1], axis[i]));
        }
    }
    return e->obj != NULL;
}

typedef struct {
    Json *wall;
    V a, b, u;
    double length, width;
} Joint;
static void heal_end(Joint *all, int n, Joint *j, V *end, V other) {
    V q = *end;
    double nearest = HUGE_VAL;
    for (int i = 0; i < n; i++) {
        Joint *k = all + i;
        if (k == j)
            continue;
        V d = sub(*end, k->a);
        double dx = dot(d, k->u), dy = cross(k->u, d);
        double reach = .75 * fmax(j->width, k->width) + 1;
        if (fabs(dy) > reach || dx < -2 * reach || dx > k->length + 2 * reach)
            continue;
        if (fabs(dy) < .5 && dist(*end, closest(*end, k->a, k->b)) < .5)
            return;
        double det = cross(j->u, k->u);
        if (fabs(det) < .15)
            continue;
        double t = dy / det;
        if (fabs(t) > reach || fabs(t) >= nearest || fabs(t) < 1e-6)
            continue;
        V spot = add(*end, mul(j->u, t));
        double pos = dot(sub(spot, k->a), k->u), over = .75 * j->width + 1;
        if (pos < -over || pos > k->length + over || dist(spot, other) < 1)
            continue;
        q = spot;
        nearest = fabs(t);
    }
    *end = q;
    j->length = dist(j->a, j->b);
    j->u = unit(sub(j->b, j->a));
}
static bool heal_walls(Step *s, Json *p) {
    Json *walls = get(p, "walls"), *levels = get(p, "levels");
    if (!count(walls))
        return true;
    Bounds box0 = {0};
    EACH (walls, i) {
        include(&box0, pt(at(walls, i), "a"));
        include(&box0, pt(at(walls, i), "b"));
    }
    V c = mul(add(box0.lo, box0.hi), .5);
    if (fabs(c.x) > 12000 || fabs(c.y) > 12000)
        s->shift = v(round(box0.lo.x / 12) * 12, round(box0.lo.y / 12) * 12);
    Joint *joints = resize(NULL, (size_t)count(walls) * sizeof(Joint));
    EACH (levels, i) {
        int n = 0;
        EACH (walls, k) {
            Json *w = at(walls, k);
            if (!is(w, "levelId", id(at(levels, i))))
                continue;
            if (n >= 8192) {
                free(joints);
                return false;
            }
            V a = sub(pt(w, "a"), s->shift), b = sub(pt(w, "b"), s->shift);
            if (fabs(a.x) >= 1e7 || fabs(a.y) >= 1e7 || fabs(b.x) >= 1e7 || fabs(b.y) >= 1e7) {
                free(joints);
                return false;
            }
            Json *curve0 = get(w, "curve");
            if (curve0) {
                setnum(curve0, "cx", num(curve0, "cx") - s->shift.x);
                setnum(curve0, "cy", num(curve0, "cy") - s->shift.y);
            }
            joints[n++] = (Joint){w, a, b, unit(sub(b, a)), dist(a, b), num(w, "thickness")};
        }
        for (int k = 0; k < n; k++) {
            Joint *j = joints + k;
            if (!get(j->wall, "curve")) {
                heal_end(joints, n, j, &j->a, j->b);
                heal_end(joints, n, j, &j->b, j->a);
            }
            setpt(j->wall, "a", j->a);
            setpt(j->wall, "b", j->b);
        }
    }
    free(joints);
    return true;
}
static const char *room_style(const char *name) {
    Json *types = get(app.lib.data, "rooms");
    if (!*name)
        return "";
    EACH (types, i) {
        Json *t = at(types, i);
        if (!_stricmp(name, id(t)) || !_stricmp(name, text(t, "label")))
            return id(t);
    }
    return "";
}
static const char *guess_room(const char *name) {
    static const struct {
        const char *terms, *id;
    } rooms[] = {{"bed|bdrm| br |sleep|nursery", "bedroom"},
                 {"bathroom|bath| wc |toilet|lav|powder|ensuite|shower", "bath"},
                 {"kitchen| kit ", "kitchen"},
                 {"dining", "dining"},
                 {"living|lounge|great room|sitting", "living"},
                 {"family| den |recreation| rec |media", "family"},
                 {"hall|corridor|entry|foyer|vestibule|lobby|landing|stair", "hall"},
                 {"closet|wardrobe|storage|pantry| wic ", "closet"},
                 {"laundry|mudroom|mud room", "laundry"},
                 {"office|study|library", "office"},
                 {"garage|carport", "garage"},
                 {"porch|deck|patio|terrace|balcony|veranda", "porch"},
                 {"utility|mech|plant room|boiler|furnace", "utility"}};
    char key[1030];
    snprintf(key, sizeof key, " %s ", name);
    for (int i = 0; i < COUNT(rooms); i++)
        if (has_term(key, rooms[i].terms) && find_id(get(app.lib.data, "rooms"), rooms[i].id))
            return rooms[i].id;
    return "";
}
static bool import_space(Step *s, Json *p, Item *e, Geometry g, Floor *l, Faces *rooms) {
    if (!rooms->n)
        return false;
    V pos = g.n >= 3 ? polygon_label(g.points, g.n, ring_area(g.points, g.n)) : flat(g.f.start);
    int i = room_at(rooms, pos);
    Json *platform = i < 0 ? NULL : rooms->room[i].tag;
    if (platform && (!get(platform, "ifcPlatformGuid") || get(platform, "ifcGuid")))
        platform = NULL;
    if (i < 0 || (rooms->room[i].tag && !platform)) {
        for (i = 0; i < rooms->n; i++) {
            Room *r = rooms->room + i;
            if (!r->tag && g.n >= 3 && inside(r->label, g.points, g.n)) {
                pos = r->label;
                break;
            }
        }
        if (i == rooms->n)
            return false;
    }
    char name[1024], type[1024], ref[1024];
    label(arg(e, 7), name);
    if (!*name)
        label(arg(e, 2), name);
    label(arg(e, 4), type);
    label(unpack(specification(s, e, "'Pset_SpaceCommon'", "'Reference'")), ref);
    const char *candidates[] = {type, ref, name}, *kind = "";
    for (int k = 0; k < COUNT(candidates) && !*kind; k++)
        kind = room_style(candidates[k]);
    for (int k = 0; k < COUNT(candidates) && !*kind; k++)
        kind = guess_room(candidates[k]);
    Json *tag = platform ? platform : create(p, "roomTags", id(l->data));
    rooms->room[i].tag = tag;
    setpt(tag, "at", pos);
    if (*name)
        setstr(tag, "name", name);
    if (*kind && !platform)
        setstr(tag, "type", kind);
    read_id(tag, e, "ifcGuid");
    return true;
}

static bool import_stair(Step *s, Json *p, Item *e, Floor *l) {
    Json *stair = node(OBJECT);
    bool known = read_design(s, e, stair, stair_design);
    bool valid = false;
    for (int i = 0; i < COUNT(stair_types); i++)
        if (is(stair, "type", stair_types[i]))
            valid = true;
    if (!known || !valid || !get(stair, "x") || !get(stair, "y")) {
        drop(stair);
        return false;
    }
    setstr(stair, "levelId", id(l->data));
    assign_entity_id(stair, "stairs");
    read_id(stair, e, "ifcGuid");
    push(ensure(p, "stairs", ARRAY), stair);
    return true;
}
static void import_finish(Step *s, Json *p, Item *e, Json *o, const char *slot) {
    char finish[1024];
    label(unpack(specification(s, e, "'O3HD_Surface'", "'Finish'")), finish);
    if (*finish)
        assign_surface(p, o, slot, finish);
}
static bool import_pier(Step *s, Json *p, Item *e, Geometry g, Floor *l) {
    if (!g.profile || g.holes || g.height < .01 || g.height > 12000 || (g.n != 4 && g.n < 8))
        return false;
    bool square = g.n == 4;
    V axis = unit(flat(g.f.x));
    if (square && length(sub(g.points[1], g.points[0])) > .01) {
        V first = unit(sub(g.points[1], g.points[0]));
        if (fabs(dot(first, axis)) < .999999)
            axis = first;
    }
    Extents size = extents(g, axis);
    if (size.width < .1 || size.width > 12000 || fabs(size.width - size.depth) > .001)
        return false;
    for (int i = 0; i < g.n; i++) {
        V delta = sub(g.points[i], size.center);
        if (square) {
            if (fabs(fabs(dot(delta, axis)) - size.width / 2) > .001 ||
                fabs(fabs(cross(delta, axis)) - size.depth / 2) > .001)
                return false;
        } else if (fabs(length(delta) - size.width / 2) > .001)
            return false;
    }
    Json *o = create(p, "piers", id(l->data));
    setxy(o, size.center);
    setstr(o, "shape", square ? "square" : "round");
    setnum(o, "width", size.width);
    setnum(o, "height", g.height);
    setnum(o, "top", g.body.start.z + g.height - l->elevation);
    setnum(o, "rotation", atan2(size.u.y, size.u.x));
    read_id(o, e, "ifcGuid");
    import_finish(s, p, e, o, "body");
    return true;
}
/* A cutting polygon belongs to the floor, so the same hole in two
   overlapping slabs must become a single editable drawing object. */
static bool duplicate_slab_cut(Step *s, Json *p, const char *level, const V *q, int n) {
    Json *slabs = get(p, "slabs");
    EACH (slabs, i) {
        if (!s->budget)
            return true;
        s->budget--;
        Json *o = at(slabs, i), *pts = get(o, "pts");
        if (!flag(o, "hole") || !is(o, "levelId", level) || count(pts) != n)
            continue;
        int k = 0;
        while (k < n && s->budget && dist(xy(at(pts, k)), q[k]) < 1e-5) {
            k++;
            s->budget--;
        }
        if (k == n)
            return true;
    }
    return false;
}
static void profile_cuts(Step *s, Geometry g, Json *obj, Json *p) {
    if (!g.holes || !nth(g.holes, 0))
        return;
    V *points = resize(NULL, MAX_POINTS * sizeof(V));
    int found = 0, vertices = g.n;
    Token *holes = g.holes;
    VALUES (holes, t) {
        if (!s->budget || found >= 256)
            break;
        Item *bound = lookup(s, t);
        if (isa(bound, "IFCFACEOUTERBOUND"))
            continue;
        bool brep = isa(bound, "IFCFACEBOUND");
        int n = curve(s, brep ? link_to(s, bound, 0) : bound, brep ? g.f : g.body, points);
        if (n < 3 || fabs(ring_area(points, n)) < .01)
            continue;
        if ((s->vertices += n) > 100000)
            break;
        Json *ring;
        if (p) {
            const char *level = text(obj, "levelId");
            if (n + vertices > 2048 || duplicate_slab_cut(s, p, level, points, n))
                continue;
            vertices += n;
            Json *hole = create(p, "slabs", level);
            setbool(hole, "hole", true);
            ring = put(hole, "pts", node(ARRAY));
        } else
            ring = push(ensure(obj, "cutouts", ARRAY), node(ARRAY));
        for (int i = 0; i < n; i++)
            push(ring, point(points[i]));
        found++;
    }
    free(points);
}
static bool import_slab(Step *s, Json *p, Item *e, Geometry g, Floor *l) {
    bool roof = eq(arg(e, 8), ".ROOF.") || isa(e->parent, "IFCROOF");
    bool deck = eq(arg(e, 4), "'Deck'") || eq(arg(e, 4), "'Porch'") || eq(arg(e, 4), "'Patio'");
    if (!roof && (eq(arg(e, 4), "'Deck Room'") || eq(arg(e, 4), "'Porch Room'"))) {
        Json *tag = create(p, "roomTags", id(l->data)), *cfg = ensure(tag, "deck", OBJECT);
        setpt(tag, "at", polygon_label(g.points, g.n, ring_area(g.points, g.n)));
        setstr(tag, "type", eq(arg(e, 4), "'Porch Room'") ? "porch" : "deck");
        read_id(tag, e, "ifcPlatformGuid");
        read_design(s, e, cfg, deck_design);
        setnum(cfg, "height", g.body.start.z + g.height - l->elevation);
        import_finish(s, p, e, tag, "floor");
        return true;
    }
    bool paved = eq(arg(e, 4), "'PAVING'");
    bool foundation = eq(arg(e, 8), ".BASESLAB.") && !roof && !deck && !paved;
    if (foundation && (!g.profile || g.n > 2048 || g.height < .01 || g.height > 12000))
        return false;
    if (!roof && !deck && !paved && !foundation) {
        if (eq(arg(e, 8), ".FLOOR.")) {
            if (!l->slab)
                l->slab = g.height;
            return true;
        }
        return false;
    }
    if (!g.profile && roof && isa(geometry(s, e, "'Body'"), "IFCFACETEDBREP"))
        return false;
    if (roof && isa(e->parent, "IFCROOF"))
        e->parent->consumed = true;
    Json *obj = create(p,
                       roof         ? "roofPlanes"
                       : deck       ? "decks"
                       : foundation ? "slabs"
                                    : "paved",
                       paved ? NULL : id(l->data));
    read_id(obj, e, "ifcGuid");
    Json *list = put(obj, roof ? "outline" : "pts", node(ARRAY));
    for (int i = 0; i < g.n; i++)
        push(list, point(g.points[i]));
    setnum(obj, "thickness", g.height);
    double top = g.body.start.z + g.height;
    if (roof) {
        V up = mul(flat(g.body.z), -1);
        double pitch = 12 * length(up) / fmax(.001, fabs(g.body.z.z));
        up = unit(up);
        Extents size = extents(g, perp(up));
        V base = sub(size.center, mul(up, size.depth / 2));
        setpt(obj, "up", up);
        setpt(obj, "baseA", add(base, mul(size.u, size.width / 2)));
        setpt(obj, "baseB", sub(base, mul(size.u, size.width / 2)));
        setnum(obj, "baseHeight",
               top + dot(sub(base, flat(g.body.start)), up) * pitch / 12 + num(l->data, "elevation") -
                   l->elevation);
        setnum(obj, "pitch", pitch);
        setstr(obj, "material", "roof-shingle-charcoal");
        read_design(s, e, obj, plane_design);
        profile_cuts(s, g, obj, NULL);
    } else if (foundation) {
        setnum(obj, "top", top - l->elevation);
        read_design(s, e, obj, slab_design);
        import_finish(s, p, e, obj, "surface");
        profile_cuts(s, g, obj, p);
    } else if (deck) {
        setnum(obj, "height", top - l->elevation);
        setstr(obj, "kind", eq(arg(e, 4), "'Patio'") ? "patio" : eq(arg(e, 4), "'Porch'") ? "porch" : "deck");
        read_design(s, e, obj, deck_design);
        import_finish(s, p, e, obj, is(obj, "kind", "patio") ? "surface" : "decking");
    } else {
        setstr(obj, "shape", "polygon");
        setstr(obj, "kind", "patio");
        if (!read_design(s, e, obj, paving_design))
            setnum(obj, "raise", top - grade_height(p));
    }
    return true;
}
static bool import_object(Json *p, Item *e, Geometry g, Floor *l) {
    Extents size = extents(g, unit(flat(g.f.x)));
    if (size.width <= 0 || size.depth <= 0 || g.height <= 0 || size.width > 1e6 || size.depth > 1e6)
        return false;
    if (isa(e, "IFCBEAM") || isa(e, "IFCBEAMSTANDARDCASE")) {
        Json *beam = create(p, "beams", id(l->data));
        if (size.depth > size.width)
            size = extents(g, perp(size.u));
        setpt(beam, "a", sub(size.center, mul(size.u, size.width / 2)));
        setpt(beam, "b", add(size.center, mul(size.u, size.width / 2)));
        setnum(beam, "depth", g.height);
        setnum(beam, "top", g.body.start.z + g.height - l->elevation);
        setnum(beam, "width", size.depth);
        read_id(beam, e, "ifcGuid");
        return true;
    }
    char tag[1024], name[1024];
    label(arg(e, 7), tag);
    label(arg(e, 2), name);
    Json *def = get(get(app.lib.data, "items"), tag);
    bool plant = isa(e, "IFCGEOGRAPHICELEMENT") && !_strnicmp(text(def, "category"), "Plants", 6);
    if (plant)
        l = NULL;
    Json *obj = create(p, "objects", id(l ? l->data : site_floor(p)));
    setstr(obj, "catalogId", def ? tag : "shape-box");
    if (*name && !is(def, "name", name))
        setstr(obj, "label", name);
    setxy(obj, size.center);
    setnum(obj, "width", size.width);
    setnum(obj, "depth", size.depth);
    setnum(obj, "height", g.height);
    setnum(obj, "rotation", atan2(size.u.y, size.u.x));
    setnum(obj, "elevation", l ? g.body.start.z - l->elevation : 0);
    read_id(obj, e, "ifcGuid");
    return true;
}
static bool import_fence(Step *s, Json *p, Item *e) {
    Json *obj = node(OBJECT);
    setstr(obj, "style", "privacy");
    setnum(obj, "height", 72);
    setnum(obj, "postSpacing", 96);
    if (!read_design(s, e, obj, fence_design) || count(get(obj, "pts")) < 2) {
        drop(obj);
        return false;
    }
    assign_entity_id(obj, "fences");
    read_id(obj, e, "ifcGuid");
    push(ensure(p, "fences", ARRAY), obj);
    return true;
}
static void import_site(Step *s, Json *p) {
    Item *e = s->site;
    if (!e)
        return;
    Frame f = identity;
    if (!eq(arg(e, 5), "$") && !placement(s, &f, link_to(s, e, 5), 0))
        return;
    f.start.x -= s->shift.x;
    f.start.y += s->shift.y;
    Json *terrain = node(OBJECT);
    if (read_design(s, e, terrain, terrain_design) && count(get(terrain, "perimeter")) >= 3)
        put(p, "terrain", terrain);
    else
        drop(terrain);
    Token *reps = shape_reps(s, e);
    VALUES (reps, t) {
        if (!s->budget)
            break;
        Item *rep = lookup(s, t);
        if (!eq(arg(rep, 1), "'FootPrint'"))
            continue;
        Token *list = arg(rep, 3);
        VALUES (list, pt0) {
            if (!s->budget || s->vertices > 100000 || count(get(p, "propertyLines")) >= MAX_PRODUCTS)
                break;
            Curve path = {0};
            curve_items(s, lookup(s, pt0), f, &path, 0);
            if (!path.failed && path.n >= 2) {
                bool closed = path.n >= 4 && dist(flat(path.points[0]), flat(path.points[path.n - 1])) < .001;
                Json *line0 = create(p, "propertyLines", NULL), *pts = put(line0, "pts", node(ARRAY));
                for (int k = 0; k < path.n - closed; k++)
                    push(pts, point(flat(path.points[k])));
                setbool(line0, "closed", closed);
                s->vertices += path.n;
            }
            free(path.points);
        }
    }
}

static bool import_opening(Step *s, Json *p, Item *e, Floor *floors, int n, V *points) {
    bool door = door_item(e), window = window_item(e);
    Item *fill = door || window ? e : NULL, *opening = fill ? fill->opening : e;
    Item *anchor = opening && wall_entity(opening->wall) ? opening->wall : NULL;
    Json *wall = anchor ? anchor->obj : NULL;
    if (!fill && !wall)
        return false;
    Geometry g = {0};
    bool ok = opening && read_geometry(s, opening, &g, points);
    if (fill && (!ok || !g.n)) {
        Frame old = ok ? g.f : identity;
        if (read_geometry(s, fill, &g, points)) {
            if (ok && !g.n && eq(arg(fill, 5), "$"))
                g.f = g.body = old;
            ok = true;
        } else if (ok)
            g = (Geometry){.f = old, .body = old, .points = points};
    }
    if (!ok || (s->vertices += g.n) > 100000)
        return false;
    Floor *l = floor_of(wall ? anchor : e, floors, n, g.body.start.z);
    bool seek_dir = g.n >= 2 && !wall;
    V u = wall ? unit(vec(wall)) : seek_dir ? long_direction(g) : unit(flat(g.f.x));
    Extents size = extents(g, u);
    double width = real(arg(fill, 9)) * s->scale, height = real(arg(fill, 8)) * s->scale;
    if (width <= 0)
        width = size.width;
    if (height <= 0)
        height = g.height;
    if (width < .1 || width > 1e5 || height < .1 || height > 1e5)
        return false;
    double sill = g.body.start.z - l->elevation;
    if (!fill && (height < 60 || sill >= 6) && !eq(arg(s->application, 2), "'Open Architect'"))
        return false;
    V center = g.n >= 2 ? size.center : flat(g.f.start);
    if (!wall || get(wall, "curve")) {
        Json *walls = get(p, "walls"), *best = NULL;
        double nearest = HUGE_VAL;
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (!is(w, "levelId", id(l->data)) || (seek_dir && fabs(dot(u, unit(vec(w)))) < .9))
                continue;
            double d = dist(center, closest(center, pt(w, "a"), pt(w, "b")));
            if (d > num(w, "thickness") * .5 + 4 || d >= nearest)
                continue;
            nearest = d;
            best = w;
        }
        if (!best)
            return false;
        wall = best;
        u = unit(vec(wall));
    }
    double offset = dot(sub(center, pt(wall, "a")), u), span = length(vec(wall));
    if (offset < -.1 || offset > span + .1 || width > span + 1)
        return false;
    Json *o = create(p, "openings", NULL);
    const char *kind = door ? "door" : window ? "window" : "opening";
    setstr(o, "kind", kind);
    setstr(o, "wallId", id(wall));
    setnum(o, "width", width);
    setnum(o, "height", height);
    setnum(o, "offset", clamp(offset, 0, span));
    if (!window && fabs(sill) < 3 && !eq(arg(s->application, 2), "'Open Architect'"))
        sill = 0;
    setnum(o, "sill", fmax(0, sill));
    char style[1024];
    label(arg(fill, 7), style);
    if (*style && is(find_id(get(app.lib.data, "styles"), style), "kind", kind))
        setstr(o, "style", style);
    read_id(o, e, "ifcGuid");
    if (door) {
        Frame f = identity;
        placement(s, &f, link_to(s, fill, 5), 0);
        bool swing = dot(flat(f.y), perp(u)) < 0;
        setbool(o, "swingRight", swing);
        Token *op = arg(fill, 11);
        if (!op || eq(op, "$") || eq(op, ".NOTDEFINED."))
            op = arg(fill, 10);
        if ((!op || eq(op, "$") || eq(op, ".NOTDEFINED.")) && fill->instance_type)
            op = arg(fill->instance_type, isa(fill->instance_type, "IFCDOORSTYLE") ? 8 : 10);
        if (op && op->len < 128) {
            char operation0[128];
            memcpy(operation0, op->raw, (size_t)op->len);
            operation0[op->len] = 0;
            if (has_term(operation0, "LEFT|RIGHT"))
                setbool(o, "hingeAtB", dot(flat(f.x), u) * (has_term(operation0, "LEFT") ? -1 : 1) > 0);
        }
    }
    read_design(s, e, o, opening_design);
    if (opening)
        opening->consumed = true;
    return true;
}
static bool furnishing(Item *e) {
    if (isa(e, "IFCFLOWTERMINAL") || isa(e, "IFCBEAM") || isa(e, "IFCBEAMSTANDARDCASE") ||
        isa(e, "IFCSYSTEMFURNITUREELEMENT"))
        return true;
    for (int i = 0; i < COUNT(classes); i++)
        if (isa(e, classes[i].entity))
            return true;
    return false;
}

static void omit_item(Step *s, Item *e) {
    if (e->consumed)
        return;
    e->consumed = true;
    char key[72] = {0};
    if (e->type.len < 3 || e->type.len >= COUNT(key) || count(s->omissions) >= 24)
        strcpy(key, "Other");
    else {
        memcpy(key, e->type.raw, (size_t)e->type.len);
        _strupr(key);
    }
    setnum(s->omissions, key, num(s->omissions, key) + 1);
    s->rejected++;
}
static bool is_opening(Item *e) {
    return isa(e, "IFCOPENINGELEMENT") || isa(e, "IFCOPENINGSTANDARDCASE");
}
static bool convert(Step *s, Json *p, int *skipped, V *points) {
    Floor floors[256] = {0};
    setnum(p, "version", 2);
    put(p, "walls", node(ARRAY));
    put(p, "wallTypes", node(ARRAY));
    if (!relationships(s, p))
        return false;
    int n = storeys(s, p, floors), products = 0;
    if (!n)
        return false;
    // Heal before projecting an opening onto its wall. Otherwise extending
    // the first end of a butt joint would also move the door along the wall.
    for (int i = 0; i < s->n; i++) {
        Item *e = s->items + i;
        if (!wall_entity(e))
            continue;
        if (++products > MAX_PRODUCTS || !s->budget)
            return false;
        Geometry g;
        bool ok = read_geometry(s, e, &g, points);
        if (!ok || !import_wall(s, p, e, g, floor_of(e, floors, n, g.f.start.z), points + MAX_POINTS)) {
            omit_item(s, e);
            ++*skipped;
        } else
            e->consumed = true;
        if ((s->vertices += g.n) > 100000)
            return false;
    }
    if (!heal_walls(s, p))
        return false;
    import_site(s, p);
    for (int i = 0; i < s->n; i++) {
        Item *e = s->items + i;
        bool slab = slab_type(e),
             stair = isa(e, "IFCSTAIR") || isa(e, "IFCRAMP") ||
                     (slab && eq(arg(e, 8), ".LANDING.") && !isa(e->parent, "IFCSTAIR")),
             fence = isa(e, "IFCRAILING") && eq(arg(e, 4), "'FENCE'");
        if (e->consumed || (!slab && !stair && !fence && !pad_type(e) && !furnishing(e)))
            continue;
        if (++products > MAX_PRODUCTS || !s->budget || s->vertices > 100000)
            return false;
        if (isa(e->parent, "IFCSTAIR") || isa(e->parent, "IFCRAMP"))
            continue;
        if (fence) {
            e->consumed = import_fence(s, p, e);
            continue;
        }
        Geometry g;
        if (!read_geometry(s, e, &g, points))
            continue;
        if ((s->vertices += g.n) > 100000)
            return false;
        Floor *l = floor_of(e, floors, n, g.body.start.z);
        if (stair)
            e->consumed = import_stair(s, p, e, l);
        else if (g.n >= 3) {
            e->consumed = slab          ? import_slab(s, p, e, g, l)
                          : pad_type(e) ? import_pier(s, p, e, g, l)
                                        : import_object(p, e, g, l);
        }
        if (!e->consumed && !e->contained && !isa(e->parent, "IFCROOF"))
            omit_item(s, e);
    }
    heights(p, floors, n);
    Faces *rooms = calloc((size_t)n, sizeof(Faces));
    if (!rooms)
        return false;
    bool ready[256] = {0}, ok = true;
    for (int i = 0; i < s->n; i++) {
        Item *e = s->items + i;
        if (!isa(e, "IFCSPACE") && !door_item(e) && !window_item(e) && !(is_opening(e) && !e->fill))
            continue;
        if (++products > MAX_PRODUCTS || !s->budget || s->vertices > 100000) {
            ok = false;
            break;
        }
        if (!isa(e, "IFCSPACE")) {
            e->consumed = import_opening(s, p, e, floors, n, points);
            if (!e->consumed)
                ++*skipped;
        } else {
            Geometry g;
            if (read_geometry(s, e, &g, points)) {
                Floor *l = floor_of(e, floors, n, g.f.start.z);
                int j = (int)(l - floors);
                if (!ready[j]) {
                    rooms[j] = detect(p, id(l->data));
                    ready[j] = true;
                }
                s->vertices += g.n;
                e->consumed = import_space(s, p, e, g, l, rooms + j);
            }
        }
        if (!e->consumed)
            omit_item(s, e);
    }
    for (int i = 0; i < n; i++)
        free_faces(rooms + i);
    free(rooms);
    if (!ok || !s->budget || s->vertices > 100000)
        return false;
    int decks = count(get(p, "decks"));
    EACH (get(p, "roomTags"), j)
        decks += get(at(get(p, "roomTags"), j), "ifcPlatformGuid") != NULL;
    for (int i = 0; i < s->n; i++) {
        Item *e = s->items + i;
        if (e->consumed || !e->contained || isa(e, "IFCBUILDINGSTOREY") || isa(e, "IFCSITE") ||
            isa(e, "IFCBUILDING") || is_opening(e))
            continue;
        if (isa(e, "IFCRAILING") && eq(arg(e, 4), "'Deck Rail'") && decks)
            continue;
        if (isa(e, "IFCSTAIR") && eq(arg(e, 2), "'Deck Steps'") && decks)
            continue;
        omit_item(s, e);
    }
    if (count(get(p, "roomTags")))
        normalize_room_tags(p);
    return count(get(p, "slabs")) || count(get(p, "piers")) || count(get(p, "walls")) ||
           count(get(p, "objects")) || count(get(p, "beams")) || count(get(p, "roofPlanes")) ||
           count(get(p, "decks")) || count(get(p, "paved")) || count(get(p, "propertyLines")) ||
           count(get(p, "fences")) || count(get(p, "stairs")) || get(p, "terrain");
}
static const wchar_t *omit_reason(const char *name) {
    if (SAME(name, "IFCSPACE"))
        return L"no enclosing room";
    if (SAME(name, "IFCDOOR") || SAME(name, "IFCWINDOW"))
        return L"missing size or matching wall";
    if (SAME(name, "IFCOPENINGELEMENT"))
        return L"unmatched void or recess";
    if (SAME(name, "IFCSTAIR") || SAME(name, "IFCRAMP"))
        return L"no editable run dimensions";
    if (SAME(name, "IFCROOF"))
        return L"no usable roof planes";
    if (SAME(name, "IFCSLAB"))
        return L"unrecognised slab";
    return L"unsupported shape or missing geometry";
}
static void import_report(Step *s, Json *p, wchar_t msg[2048]) {
    char schema[1024], name[1024], program[1024], version[1024];
    label(s->schema >= 0 ? nth(nth(s->values + s->schema, 0), 0) : NULL, schema);
    label(arg(s->project, 5), name);
    if (!*name)
        label(arg(s->project, 2), name);
    label(arg(s->application, 2), program);
    label(arg(s->application, 1), version);
    if (!*program && s->header >= 0) {
        label(nth(s->values + s->header, 5), program);
        if (!*program)
            label(nth(s->values + s->header, 4), program);
    }
    wchar_t title[192], source[192], schema0[64], rev[96];
    wide(title, COUNT(title), *name ? name : "Untitled project");
    wide(source, COUNT(source), *program ? program : "Unknown application");
    wide(schema0, COUNT(schema0), *schema ? schema : "IFC");
    wide(rev, COUNT(rev), *version && !strstr(program, version) ? version : "");
    int doors = 0, windows = 0;
    Json *ops = get(p, "openings");
    EACH (ops, i) {
        doors += is(at(ops, i), "kind", "door");
        windows += is(at(ops, i), "kind", "window");
    }
    int decks = count(get(p, "decks"));
    EACH (get(p, "roomTags"), j)
        decks += get(at(get(p, "roomTags"), j), "ifcPlatformGuid") != NULL;
    swprintf(msg, 2048,
             L"Import %s as a new plan?\n%s, %hs, %s %s\n\n"
             L"Floors %d    Walls %d    Wall types %d    Rooms %d\n"
             L"Doors %d    Windows %d    Cased openings %d\n"
             L"Roof planes %d    Beams %d    Stairs %d    Decks %d\n"
             L"Objects and plants %d    Property lines %d    Fences %d    Paved areas %d",
             title, schema0, s->units, source, rev, count(get(p, "levels")), count(get(p, "walls")),
             count(get(p, "wallTypes")), count(get(p, "roomTags")), doors, windows,
             count(ops) - doors - windows, count(get(p, "roofPlanes")), count(get(p, "beams")),
             count(get(p, "stairs")), decks, count(get(p, "objects")), count(get(p, "propertyLines")),
             count(get(p, "fences")), count(get(p, "paved")));
    if (count(get(p, "slabs")) || count(get(p, "piers"))) {
        wchar_t foundation[120];
        int holes = 0;
        EACH (get(p, "slabs"), j)
            holes += flag(at(get(p, "slabs"), j), "hole");
        swprintf(foundation, COUNT(foundation), L"\nConcrete slabs %d    Holes %d    Piers and pads %d",
                 count(get(p, "slabs")) - holes, holes, count(get(p, "piers")));
        wcscat(msg, foundation);
    }
    if (!count(get(p, "walls")))
        wcscat(msg, L"\nNo walls were found.");
    if (s->assumed)
        wcscat(msg, L"\nThe file has no length unit. Metres were assumed.");
    if (length(s->shift) > 0)
        wcscat(msg, L"\nThe building was moved near the plan origin.");
    if (s->rejected) {
        size_t n = wcslen(msg);
        swprintf(msg + n, 2048 - n, L"\n\nItems omitted %d", s->rejected);
        EACH (s->omissions, i) {
            if (i >= 6) {
                wcscat(msg, L"\nOther types omitted.");
                break;
            }
            Json *q = at(s->omissions, i);
            n = wcslen(msg);
            if (n > 1760)
                break;
            swprintf(msg + n, 2048 - n, L"\n%d %hs (%s)", (int)q->number, q->key, omit_reason(q->key));
        }
    }
    wcscat(msg, L"\n\nPlease check the imported plan before using it.");
}
Json *read_ifc_details(const wchar_t *path, int *skipped, wchar_t summary[2048]) {
    *skipped = 0;
    FILE *f = _wfopen(path, L"rb");
    if (!f)
        return NULL;
    int64_t size = _filelengthi64(_fileno(f));
    Json *p = NULL;
    if (size > 0 && size <= LIMIT) {
        char *raw = resize(NULL, (size_t)size + 1);
        raw[size] = 0;
        Step s = {.budget = 6000000, .omissions = node(OBJECT)};
        if (fread(raw, 1, (size_t)size, f) == (size_t)size && !memchr(raw, 0, (size_t)size) &&
            index_file(&s, raw)) {
            V *points = resize(NULL, 2 * MAX_POINTS * sizeof(V));
            p = node(OBJECT);
            if (!convert(&s, p, skipped, points)) {
                drop(p);
                p = NULL;
            }
            if (p && summary)
                import_report(&s, p, summary);
            free(points);
        }
        drop(s.omissions);
        free(s.links);
        free(s.values);
        free(s.items);
        free(raw);
    }
    fclose(f);
    return p;
}

Json *read_ifc(const wchar_t *path, int *skipped) {
    return read_ifc_details(path, skipped, NULL);
}
