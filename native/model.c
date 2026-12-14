#include "house.h"
#include <time.h>

static const char *const collections[] = {
    "levels",        "walls",         "openings",     "roomTags",       "objects",          "cadShapes",
    "dimensions",    "annotations",   "stairs",       "roofPlanes",     "cameras",          "paved",
    "decks",         "wires",         "beams",        "mepRuns",        "walkPaths",        "slabs",
    "piers",         "ceilingPlanes", "framingLines", "framingMembers", "moldingPolylines", "cornerTrims",
    "propertyLines", "fences",        "terrainWalls", "wallRegions",    "gableLines",       "dormers",
    "skylights",     "countertops",   "backsplashes", "cadBlocks",      "cadBlockDefs",     "sunAngles",
    "planSchedules", "cadImports",    "layerSets",    "textures"};
void isolate_entities(Json *p, Json *ids) {
    for (int k = 0; k < COUNT(collections); k++) {
        const char *group = collections[k];
        if (SAME(group, "levels") || SAME(group, "cadBlockDefs") || SAME(group, "layerSets") ||
            SAME(group, "textures"))
            continue;
        Json *list = get(p, group);
        int n = 0;
        EACH (list, i) {
            Json *o = at(list, i);
            if (get(ids, id(o)) || (SAME(group, "openings") && flag(ids, text(o, "wallId"))) ||
                (SAME(group, "roofPlanes") && get(ids, text(o, "dormerId"))))
                list->child[n++] = o;
            else
                drop(o);
        }
        if (list)
            list->n = n;
    }
}
Json *settings(Json *p) {
    return get(p, "settings");
}
Json *host(Json *p, Json *o) {
    return find_id(get(p, "walls"), text(o, "wallId"));
}
static void defaults(Json *obj, const char *key, double x) {
    if (!get(obj, key))
        setnum(obj, key, x);
}
static bool valid_point(Json *j) {
    return j && j->kind == OBJECT && fabs(number(j, "x", 1e8)) < 1e7 && fabs(number(j, "y", 1e8)) < 1e7;
}
void restack(Json *p) {
    Json *a = get(p, "levels");
    int base = 0;
    while (base + 1 < count(a) && is(at(a, base), "kind", "basement"))
        base++;
    Json *floor = at(a, base);
    if (!is(floor, "kind", "floor"))
        setstr(floor, "kind", "floor");
    setnum(floor, "elevation", 0);
    for (int i = base + 1; i < count(a); i++) {
        Json *prev = at(a, i - 1), *l = at(a, i);
        setnum(l, "elevation", num(prev, "elevation") + num(prev, "height") + num(l, "floorThickness"));
    }
    for (int i = base - 1; i >= 0; i--) {
        Json *above = at(a, i + 1), *l = at(a, i);
        setnum(l, "elevation", num(above, "elevation") - num(above, "floorThickness") - num(l, "height"));
    }
}
void assign_entity_id(Json *obj, const char *collection) {
    static unsigned int serial;
    char name[64];
    snprintf(name, sizeof name, "%c%llx-%x-%x", *collection, (unsigned long long)time(NULL), (unsigned)clock(),
             ++serial);
    setstr(obj, "id", name);
}
Json *create(Json *p, const char *collection, const char *level) {
    Json *a = get(p, collection);
    if (!a)
        a = put(p, collection, node(ARRAY));
    Json *obj = push(a, node(OBJECT));
    assign_entity_id(obj, collection);
    if (level)
        setstr(obj, "levelId", level);
    return obj;
}
static void fill(Json *obj, const char *key, Kind kind) {
    if (!get(obj, key))
        put(obj, key, node(kind));
}
static void normalize_schedules(Json *p) {
    Json *a = get(p, "planSchedules");
    if (a && a->kind != ARRAY) {
        unset(p, "planSchedules");
        return;
    }
    for (int i = count(a) - 1; i >= 0; i--) {
        Json *r = at(a, i);
        if (!*id(r) || !*text(r, "scheduleId") || !valid_point(get(r, "at")) ||
            !find_id(get(p, "levels"), text(r, "levelId"))) {
            remove_at(a, i);
            continue;
        }
        if (num(r, "size") <= 0)
            setnum(r, "size", 6);
    }
}
/* Keep the editable per-floor label independent of any particular room.
   The position itself follows the footprint and need not be saved. */
static void normalize_living_labels(Json *p) {
    Json *levels = get(p, "levels");
    if (!get(p, "livingAreaLabels") || get(p, "livingAreaLabels")->kind != OBJECT)
        put(p, "livingAreaLabels", node(OBJECT));
    Json *labels = get(p, "livingAreaLabels");
    for (int i = count(labels) - 1; i >= 0; i--)
        if (at(labels, i)->kind != OBJECT || !find_id(levels, at(labels, i)->key))
            remove_at(labels, i);
    EACH (levels, i)
        fill(labels, id(at(levels, i)), OBJECT);
}
static void prune_layers(Json *p);
static void remove_duplicate_walls(Json *p);
bool gable_covers(Json *line, const char *opening) {
    if (!opening || !*opening)
        return false;
    if (is(line, "openingId", opening))
        return true;
    Json *links = get(line, "otherOpeningIds");
    EACH (links, k)
        if (SAME(str(at(links, k)), opening))
            return true;
    return false;
}
// An opening can belong to a shared gable. Promote a surviving member when
// the original opening disappears, including when pasting a partial group.
bool relink_gable(Json *line, Json *openings) {
    Json *more = get(line, "otherOpeningIds");
    if (!more && !get(line, "openingId"))
        return true;
    bool paste = openings && openings->kind == OBJECT;
    const char *old = text(line, "openingId");
    if (!more && !paste)
        return find_id(openings, old) != NULL;
    const char *first = paste ? text(openings, old) : id(find_id(openings, old));
    Json *links = NULL;
    EACH (more, i) {
        const char *key = str(at(more, i));
        const char *next = paste ? text(openings, key) : id(find_id(openings, key));
        if (!*next || SAME(first, next))
            continue;
        if (!*first)
            first = next;
        else {
            if (!links)
                links = node(ARRAY);
            push(links, string_value(next));
        }
    }
    if (*first)
        setstr(line, "openingId", first);
    else
        unset(line, "openingId");
    if (links)
        put(line, "otherOpeningIds", links);
    else
        unset(line, "otherOpeningIds");
    return *first != 0;
}
static void prune_roof_links(Json *p) {
    Json *levels = get(p, "levels"), *openings = get(p, "openings");
    const char *sets[] = {"gableLines", "dormers", "skylights", "roofPlanes"};
    for (int k = 0; k < COUNT(sets); k++) {
        Json *list = get(p, sets[k]);
        for (int i = count(list) - 1; i >= 0; i--) {
            Json *o = at(list, i);
            if (!find_id(levels, text(o, "levelId")) || (k == 0 && !relink_gable(o, openings)) ||
                (k == 3 && count(get(o, "outline")) < 3))
                erase(p, o);
        }
    }
}
static bool migrate(Json *p) {
    if ((num(p, "version") != 1 && num(p, "version") != 2) || !get(p, "walls"))
        return false;
    bool old = num(p, "version") == 1, had_roof = get(p, "roofPlanes") != NULL;
    normalize_schedules(p);
    setnum(p, "version", 2);
    if (!*text(p, "ifcProjectId"))
        assign_project_id(p);
    for (int i = 0; i < COUNT(collections); i++) {
        fill(p, collections[i], ARRAY);
        Json *a = get(p, collections[i]);
        if (a->kind != ARRAY)
            return false;
        EACH (a, k)
            if (at(a, k)->kind != OBJECT)
                return false;
    }
    fill(p, "settings", OBJECT);
    fill(p, "materials", OBJECT);
    fill(p, "layers3d", OBJECT);
    Json *s = settings(p);
    if (s->kind != OBJECT)
        return false;
    if (!get(s, "autoRoof"))
        setbool(s, "autoRoof", !old && !had_roof);
    defaults(s, "roofPitch", 6);
    defaults(s, "roofThickness", 8.75);
    defaults(s, "eaveOverhang", 18);
    defaults(s, "gableOverhang", 12);
    defaults(s, "rafterDepth", 7.25);
    defaults(s, "fasciaHeight", 7.25);
    if (!get(s, "roofFraming"))
        setstr(s, "roofFraming", "rafters");
    if (!get(s, "roofMaterial"))
        setstr(s, "roofMaterial", "roof-shingle-charcoal");
    if (!get(s, "soffit"))
        setstr(s, "soffit", "boxed");
    if (!get(s, "gutters"))
        setbool(s, "gutters", true);
    defaults(s, "exteriorWallThickness", 6);
    defaults(s, "interiorWallThickness", 4.5);
    defaults(s, "ceilingHeight", 96);
    defaults(s, "floorThickness", 12);
    if (get(s, "roomLabels")) {
        Json *labels = get(s, "roomLabels");
        if (num(labels, "rev") < 2)
            unset(labels, "unspecified");
        setnum(labels, "rev", 2);
    }
    defaults(s, "northAngle", 0);
    defaults(s, "latitude", 39.1);
    defaults(s, "longitude", -94.6);
    fill(s, "door", OBJECT);
    fill(s, "window", OBJECT);
    normalize_plan_units(p);
    defaults(get(s, "door"), "width", 36);
    defaults(get(s, "door"), "height", 80);
    defaults(get(s, "window"), "width", 36);
    defaults(get(s, "window"), "height", 48);
    defaults(get(s, "window"), "sill", 32);
    Json *levels = get(p, "levels");
    if (!count(levels))
        push(levels, node(OBJECT));
    if (count(levels) > 256)
        return false;
    EACH (levels, i) {
        Json *l = at(levels, i);
        char buf[48];
        if (!*id(l)) {
            snprintf(buf, sizeof buf, "L%d", i + 1);
            setstr(l, "id", buf);
        }
        if (find_id(levels, id(l)) != l)
            return false;
        if (!*text(l, "name")) {
            snprintf(buf, sizeof buf, "Floor %d", i + 1);
            setstr(l, "name", buf);
        }
        defaults(l, "height", num(s, "ceilingHeight"));
        defaults(l, "floorThickness", num(s, "floorThickness"));
        if (!is(l, "kind", "basement"))
            setstr(l, "kind", "floor");
        if (num(l, "height") <= 0 || num(l, "height") > 1e5 || fabs(num(l, "floorThickness")) > 1e5)
            return false;
    }
    restack(p);
    const char *first = id(at(levels, 0));
    EACH (levels, i)
        if (is(at(levels, i), "kind", "floor")) {
            first = id(at(levels, i));
            break;
        }
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!valid_point(get(w, "a")) || !valid_point(get(w, "b")) || !*id(w))
            return false;
        defaults(w, "height", num(s, "ceilingHeight"));
        defaults(w, "thickness", num(s, "exteriorWallThickness"));
        if (num(w, "height") < 0 || num(w, "height") > 1e5 || fabs(num(w, "thickness")) > 1e5)
            return false;
    }
    for (int i = 1; i <= 4; i++)
        if (i != 2) {
            Json *a = get(p, collections[i]);
            EACH (a, j)
                if (!*text(at(a, j), "levelId"))
                    setstr(at(a, j), "levelId", first);
        }
    Json *ops = get(p, "openings");
    EACH (ops, i) {
        Json *o = at(ops, i);
        defaults(o, "sill", 0);
        defaults(o, "width", 36);
        defaults(o, "height", 80);
        if (!*text(o, "kind"))
            setstr(o, "kind", "door");
    }
    Json *sets = get(p, "layerSets");
    if (!count(sets)) {
        Json *l = push(sets, node(OBJECT));
        setstr(l, "id", "working");
        setstr(l, "name", "Working Plan");
    }
    if (!find_id(sets, text(p, "activeLayerSet")))
        setstr(p, "activeLayerSet", id(at(sets, 0)));
    EACH (sets, i)
        fill(at(sets, i), "overrides", OBJECT);
    Json *planes = get(p, "roofPlanes");
    EACH (planes, i) {
        Json *r = at(planes, i);
        if (!valid_point(get(r, "baseB")) && valid_point(get(r, "baseA")))
            setpt(r, "baseB", sub(pt(r, "baseA"), perp(pt(r, "up"))));
        defaults(r, "thickness", 9);
        if (!*text(r, "levelId"))
            setstr(r, "levelId", first);
    }
    remove_duplicate_walls(p);
    normalize_wall_types(p, true, old);
    normalize_openings(p, true);
    prune_roof_links(p);
    normalize_decks(p, true);
    normalize_room_tags(p);
    normalize_foundation(p, old);
    if (!sync_foundation(p, false))
        return false;
    // An older file can omit the plane collection. An explicit empty collection
    // represents a roof the user removed deliberately.
    if (flag(s, "autoRoof") && !rebuild_roofs(p, NULL, NULL))
        setbool(s, "autoRoof", false);
    if (!refresh_children(p))
        return false;
    normalize_structure(p, true);
    normalize_stairs(p, true);
    normalize_frames(p, true);
    normalize_materials(p);
    normalize_cabinets(p);
    normalize_fixtures(p, true);
    normalize_plants(p);
    normalize_cad(p);
    normalize_imports(p, true);
    normalize_trim(p, true);
    normalize_electrical(p, true);
    normalize_mep(p, true);
    normalize_layout(p, true);
    normalize_dimensions(p, true);
    normalize_cameras(p, true);
    normalize_solar(p, true);
    normalize_render(p, true);
    site_normalize(p, true);
    normalize_living_labels(p);
    normalize_regions(p);
    prune_layers(p);
    return true;
}
bool entity_collection(const char *group) {
    for (int i = 0; i < COUNT(collections); i++)
        if (SAME(collections[i], group))
            return true;
    return false;
}
const char *entity_group(Json *p, Json *item) {
    int position;
    return entity_position(p, item, &position);
}
const char *entity_position(Json *p, Json *item, int *index) {
    *index = -1;
    if (!item)
        return "";
    if (item == get(p, "foundation") && flag(item, "built"))
        return "foundation";
    for (int i = 0; i < COUNT(collections); i++) {
        Json *a = get(p, collections[i]);
        EACH (a, j)
            if (at(a, j) == item) {
                *index = j;
                return collections[i];
            }
    }
    Json *t = get(p, "terrain");
    if (t == item)
        return "terrain";
    Json *labels = get(p, "livingAreaLabels");
    EACH (labels, i)
        if (at(labels, i) == item) {
            *index = i;
            return "livingAreaLabels";
        }
    Json *shadows = get(p, "sunShadows");
    EACH (shadows, i)
        if (at(shadows, i) == item) {
            *index = i;
            return "sunShadows";
        }
    const char *groups[] = {"points", "lines", "modifiers", "breaks"};
    for (int i = 0; i < COUNT(groups); i++) {
        Json *a = get(t, groups[i]);
        EACH (a, j)
            if (at(a, j) == item) {
                *index = j;
                return groups[i];
            }
    }
    return automatic_room(item) ? "roomTags" : "";
}
const char *entity_type(const char *group) {
    static const char *const names[][2] = {{"walls", "wall"},
                                           {"livingAreaLabels", "living-area"},
                                           {"openings", "opening"},
                                           {"roomTags", "room"},
                                           {"objects", "object"},
                                           {"cadShapes", "cad"},
                                           {"cadBlocks", "cad-block"},
                                           {"cadImports", "cad-import"},
                                           {"dimensions", "dimension"},
                                           {"planSchedules", "plan-schedule"},
                                           {"annotations", "annotation"},
                                           {"stairs", "stair"},
                                           {"roofPlanes", "roofPlane"},
                                           {"skylights", "skylight"},
                                           {"dormers", "dormer"},
                                           {"gableLines", "gableLine"},
                                           {"cameras", "camera"},
                                           {"decks", "deck"},
                                           {"countertops", "countertop"},
                                           {"backsplashes", "backsplash"},
                                           {"wires", "wire"},
                                           {"beams", "beam"},
                                           {"mepRuns", "run"},
                                           {"walkPaths", "walkpath"},
                                           {"wallRegions", "wall-region"},
                                           {"framingLines", "framing-line"},
                                           {"framingMembers", "framing-member"},
                                           {"moldingPolylines", "molding-polyline"},
                                           {"cornerTrims", "corner-trim"},
                                           {"propertyLines", "property-line"},
                                           {"terrainWalls", "terrain-wall"},
                                           {"fences", "fence"},
                                           {"points", "elev-point"},
                                           {"lines", "elev-line"},
                                           {"modifiers", "terrain-mod"},
                                           {"breaks", "terrain-break"},
                                           {"sunAngles", "sunangle"},
                                           {"sunShadows", "sunshadow"},
                                           {"slabs", "slab"},
                                           {"piers", "pier"},
                                           {"ceilingPlanes", "ceilingPlane"},
                                           {"siteFeatures", "siteFeature"},
                                           {"moldings", "molding"}};
    for (int i = 0; i < COUNT(names); i++)
        if (SAME(group, names[i][0]))
            return names[i][1];
    return group;
}
const char *entity_kind(const char *group, Json *o) {
    if (SAME(group, "annotations")) {
        if (is(o, "kind", "north"))
            return "north-arrow";
        if (is(o, "kind", "cloud"))
            return "revision-cloud";
        if (*text(o, "kind"))
            return text(o, "kind");
    }
    return entity_type(group);
}
/* Layer references are typed. A wall and a fixture imported with the same
   identifier can still have separate layers. The identifier may contain ':'. */
static bool type_prefix(const char *key, const char *type) {
    size_t n = strlen(type);
    return !strncmp(key, type, n) && key[n] == ':';
}
static bool layer_ref(Json *p, Json *entry, Json *o, const char *fallback) {
    const char *key = entry->key, *sep = key ? strchr(key, ':') : NULL;
    if (!sep || !o)
        return false;
    const char *identifier = *id(o) ? id(o) : o->key;
    if (!identifier || !*identifier || !SAME(sep + 1, identifier))
        return false;
    const char *group = entity_group(p, o);
    if (!*group)
        return false;
    if (SAME(group, "roomTags") && type_prefix(key, "room-label"))
        return !fallback || SAME(fallback, "room-labels") || SAME(fallback, "room-dims");
    return type_prefix(key, entity_kind(group, o)) || type_prefix(key, group) ||
           (SAME(group, "mepRuns") && type_prefix(key, "mepRun")) ||
           (SAME(group, "walkPaths") && type_prefix(key, "walkPath")) ||
           (SAME(group, "annotations") && type_prefix(key, "annotation"));
}
void clear_layer(Json *p, Json *o) {
    Json *over = get(p, "objectLayers");
    for (int i = count(over) - 1; i >= 0; i--)
        if (layer_ref(p, at(over, i), o, NULL))
            remove_at(over, i);
    if (over && !count(over))
        unset(p, "objectLayers");
}
void set_object_layer(Json *p, Json *o, const char *layer) {
    if (!o)
        return;
    const char *group = entity_group(p, o), *kind = entity_kind(group, o);
    const char *identifier =
        SAME(group, "livingAreaLabels") || SAME(group, "sunShadows") || SAME(group, "terrain") ? o->key : id(o);
    if (!*kind || !identifier || !*identifier)
        return;
    char *value = layer && *layer ? _strdup(layer) : NULL;
    clear_layer(p, o);
    if (value) {
        size_t n = strlen(kind) + strlen(identifier) + 2;
        char *key = resize(NULL, n);
        snprintf(key, n, "%s:%s", kind, identifier);
        setstr(ensure(p, "objectLayers", OBJECT), key, value);
        free(key);
        free(value);
    }
}
const char *object_layer(Json *p, Json *o, const char *fallback) {
    Json *over = get(p, "objectLayers");
    if (o && count(over)) {
        EACH (over, i) {
            Json *entry = at(over, i);
            if (*str(entry) && layer_ref(p, entry, o, fallback))
                return str(entry);
        }
    }
    return fallback;
}
static void prune_layers(Json *p) {
    Json *users = get(p, "userLayers"), *over = get(p, "objectLayers");
    if (users && (users->kind != ARRAY || !count(users))) {
        unset(p, "userLayers");
        users = NULL;
    }
    if (!over)
        return;
    if (over->kind != OBJECT) {
        unset(p, "objectLayers");
        return;
    }
    for (int i = count(over) - 1; i >= 0; i--) {
        Json *e = at(over, i);
        const char *layer = str(e), *key = e->key, *sep = key ? strchr(key, ':') : NULL;
        bool gone = !*layer || !sep || !sep[1] || (!strncmp(layer, "user:", 5) && !find_id(users, layer + 5));
        if (!gone) {
            const char *id0 = sep + 1;
            if (type_prefix(key, "room") || type_prefix(key, "room-label"))
                gone = !!strncmp(id0, "auto:", 5) && !find_id(get(p, "roomTags"), id0);
            else if (type_prefix(key, "wall"))
                gone = !find_id(get(p, "walls"), id0);
            else if (type_prefix(key, "opening"))
                gone = !find_id(get(p, "openings"), id0);
            else if (type_prefix(key, "object"))
                gone = !find_id(get(p, "objects"), id0);
            else if (type_prefix(key, "living-area"))
                gone = !find_id(get(p, "levels"), id0);
            else if (type_prefix(key, "sunshadow"))
                gone = !get(get(p, "sunShadows"), id0);
            else if (type_prefix(key, "sunangle"))
                gone = !find_id(get(p, "sunAngles"), id0);
            else if (type_prefix(key, "terrain"))
                gone = !get(p, "terrain");
            else if (type_prefix(key, "foundation"))
                gone = !flag(get(p, "foundation"), "built");
        }
        if (gone)
            remove_at(over, i);
    }
    if (!count(over))
        unset(p, "objectLayers");
}
bool object_visible(Json *p, Json *o, const char *fallback, bool three) {
    return visible(p, object_layer(p, o, fallback), three);
}
Json *visibility(Json *p, bool three) {
    return three ? get(p, "layers3d")
                 : get(find_id(get(p, "layerSets"), text(p, "activeLayerSet")), "overrides");
}
bool visible(Json *p, const char *layer, bool three) {
    if (!layer || !*layer)
        return true;
    Json *over = visibility(p, three);
    if (get(over, layer))
        return flag(over, layer);
    if ((three && (SAME(layer, "plumbing") || SAME(layer, "hvac") || SAME(layer, "room-labels-3d"))) ||
        (!three && SAME(layer, "opening-headers")) || SAME(layer, "framing") || SAME(layer, "framing-labels"))
        return false;
    if (!strncmp(layer, "user:", 5))
        return option(find_id(get(p, "userLayers"), layer + 5), three ? "visible3d" : "visible", true);
    return true;
}
/* Undo steps share the serialized values of unchanged top-level fields.
   Layer display choices are saved but survive undo and redo. Keep resources
   referenced by undoable geometry (pictures, materials) with that geometry. */
struct HistoryField {
    size_t len;
    int refs;
    char *data;
    uint64_t drawing_stamp;
};
/* A sheet edit changes the document revision, but it leaves the drawing
   intact. Hash each retained model field once, then combine those stamps
   to identify the same model across sheet edits, undo, and redo. */
static uint64_t drawing_fields(const Document *d, bool display) {
    uint64_t hash = UINT64_C(14695981039346656037);
    const HistoryFields *sets[] = {&d->history[d->current].data, &d->display};
    for (int k = 0; k < (display ? COUNT(sets) : 1); k++)
        for (int i = 0; i < sets[k]->n; i++) {
            uint64_t h = sets[k]->fields[i]->drawing_stamp;
            if (h)
                hash = (hash ^ h) * UINT64_C(1099511628211);
        }
    return hash;
}
uint64_t drawing_revision(const Document *d) {
    return drawing_fields(d, true);
}
/* The inventory deliberately measures every layer. A checkbox change
   alone should not regenerate and measure all floors of the building. */
uint64_t layer_style_revision(const Document *d) {
    return drawing_fields(d, false);
}
Json *saved_walls(const Document *d) {
    const HistoryFields *data = &d->history[d->current].data;
    const char name[] = "\"walls\":";
    size_t n = sizeof name - 1;
    for (int i = 0; i < data->n; i++) {
        const HistoryField *f = data->fields[i];
        if (f->len > n && !memcmp(f->data, name, n))
            return parse(f->data + n, f->len - n);
    }
    return NULL;
}
static bool display_field(const char *key) {
    static const char *const names[] = {"layerSets",       "activeLayerSet", "layers3d",        "layerLocks",
                                        "framingOverview", "rendering",      "renderBackdrops", "renderViews"};
    for (int i = 0; i < COUNT(names); i++)
        if (SAME(key, names[i]))
            return true;
    return false;
}
static void free_fields(Document *d, HistoryFields *a) {
    for (int i = 0; i < a->n; i++) {
        HistoryField *f = a->fields[i];
        if (--f->refs == 0) {
            d->bytes -= sizeof *f + f->len;
            free(f);
        }
    }
    d->bytes -= sizeof *a->fields * (size_t)a->n;
    free(a->fields);
    *a = (HistoryFields){0};
}
static void free_step(Document *d, Snapshot *s) {
    free_fields(d, &s->data);
    free(s->json);
    *s = (Snapshot){0};
}
static bool same_fields(HistoryFields a, HistoryFields b) {
    if (a.n != b.n)
        return false;
    for (int i = 0; i < a.n; i++)
        if (a.fields[i] != b.fields[i])
            return false;
    return true;
}
static HistoryField *retain_field(Document *d, const char *s, size_t n, HistoryFields old, int index) {
    /* Most edits change no field order. A nearby match covers insertions
       and removals without a quadratic search of imported extensions. */
    int offsets[] = {0, 1, -1, 2, -2};
    for (int i = 0; i < COUNT(offsets); i++) {
        int k = index + offsets[i];
        if (k < 0 || k >= old.n)
            continue;
        HistoryField *f = old.fields[k];
        if (f->len == n && !memcmp(f->data, s, n)) {
            f->refs++;
            return f;
        }
    }
    HistoryField *f = resize(NULL, sizeof *f + n);
    f->data = (char *)(f + 1);
    d->bytes += sizeof *f + n;
    f->refs = 1;
    f->drawing_stamp = 0;
    f->len = n;
    memcpy(f->data, s, n);
    return f;
}
static void capture_fields(Document *d, Snapshot *s, HistoryFields *display, const size_t *starts) {
    Json *p = d->plan;
    HistoryFields before = d->history[d->current].data;
    int count_view = 0;
    EACH (p, i)
        if (display_field(at(p, i)->key))
            count_view++;
    d->bytes += (size_t)count(p) * sizeof *display->fields;
    if (count_view)
        display->fields = resize(NULL, sizeof *display->fields * (size_t)count_view);
    if (count_view < count(p))
        s->data.fields = resize(NULL, sizeof *s->data.fields * (size_t)(count(p) - count_view));
    EACH (p, i) {
        bool view = display_field(at(p, i)->key);
        HistoryFields *dst = view ? display : &s->data;
        size_t len = starts[i + 1] - starts[i] - 1;
        dst->fields[dst->n] = retain_field(d, s->json + starts[i], len, view ? d->display : before, dst->n);
        HistoryField *item = dst->fields[dst->n];
        Json *field0 = at(p, i);
        if (item->refs == 1 && !SAME(field0->key, "layout") && !SAME(field0->key, "layoutImages") &&
            !SAME(field0->key, "drawingSheet"))
            item->drawing_stamp = json_stamp(0, field0);
        dst->n++;
    }
}
static char *assemble_fields(HistoryFields data, HistoryFields display) {
    HistoryFields groups[] = {data, display};
    size_t size = 2;
    for (int i = 0; i < COUNT(groups); i++)
        for (int j = 0; j < groups[i].n; j++) {
            size += groups[i].fields[j]->len + (size > 2 ? 1 : 0);
            if (size > LIMIT)
                return NULL;
        }
    char *s = resize(NULL, size + 1);
    size_t pos = 0;
    s[pos++] = '{';
    for (int i = 0; i < COUNT(groups); i++)
        for (int j = 0; j < groups[i].n; j++) {
            HistoryField *f = groups[i].fields[j];
            if (pos > 1)
                s[pos++] = ',';
            memcpy(s + pos, f->data, f->len);
            pos += f->len;
        }
    s[pos++] = '}';
    s[pos] = 0;
    return s;
}
void release_doc(Document *d) {
    terrain_forget(d);
    drop(d->schedule_cache);
    drop(d->plan);
    for (int i = 0; i <= d->last; i++)
        free_step(d, &d->history[i]);
    free_fields(d, &d->display);
    memset(d, 0, sizeof *d);
}

static uint64_t room_stamp(Json *p) {
    Json *tags = get(p, "roomTags");
    if (!count(tags))
        return 0;
    uint64_t stamp = json_stamp(0, get(p, "walls"));
    EACH (tags, i) {
        Json *t = at(tags, i);
        stamp = json_stamp(stamp, get(t, "id"));
        stamp = json_stamp(stamp, get(t, "levelId"));
        stamp = json_stamp(stamp, get(t, "at"));
    }
    return stamp;
}
static void center_room_tags(Json *p) {
    Json *tags = get(p, "roomTags"), *levels = get(p, "levels");
    if (!count(tags))
        return;
    EACH (levels, i) {
        const char *level = id(at(levels, i));
        int k = 0;
        while (k < count(tags) && !is(at(tags, k), "levelId", level))
            k++;
        if (k == count(tags))
            continue;
        Faces rooms = detect(p, level);
        for (int j = 0; j < rooms.n; j++) {
            Room *r = rooms.room + j;
            if (!r->tag)
                continue;
            V pos = v(round(r->label.x * 100) / 100, round(r->label.y * 100) / 100);
            if (dist(pt(r->tag, "at"), pos) > .00001 && room_at(&rooms, pos) == j)
                setpt(r->tag, "at", pos);
        }
        free_faces(&rooms);
    }
}
static uint64_t roof_stamp(Json *p) {
    Json *s = settings(p);
    bool auto0 = flag(s, "autoRoof");
    const char *sets[] = {"roofPlanes", "dormers", "skylights", "levels",
                          "gableLines", "walls",   "roomTags",  "roomTypeEdits"};
    uint64_t h = json_stamp(0, get(s, "autoRoof"));
    for (int i = 0; i < (auto0 ? COUNT(sets) : 3); i++)
        h = json_stamp(h, get(p, sets[i]));
    EACH (s, i) {
        Json *field = at(s, i);
        const char *k = field->key;
        if (!strncmp(k, "roof", 4) || SAME(k, "eaveOverhang") || SAME(k, "gableOverhang") ||
            SAME(k, "rafterDepth") || SAME(k, "fasciaHeight"))
            h = json_stamp(h, field);
    }
    return h;
}

bool load_doc(Document *d, Json *p) {
    if (!migrate(p)) {
        drop(p);
        return false;
    }
    center_room_tags(p);
    size_t *starts = resize(NULL, sizeof *starts * ((size_t)count(p) + 1));
    Snapshot initial = {.json = encode_fields(p, starts)};
    if (!initial.json) {
        free(starts);
        drop(p);
        return false;
    }
    release_doc(d);
    // Keep clipboard links local to one loaded document, even across undo and redo.
    static uint32_t next_instance;
    d->instance = ++next_instance;
    d->plan = p;
    terrain_reset(d);
    d->room_stamp = room_stamp(p);
    d->roof_stamp = roof_stamp(p);
    d->shadow_stamp = shadow_revision(p);
    HistoryFields display = {0};
    capture_fields(d, &initial, &display, starts);
    free(starts);
    d->display = display;
    strcpy(initial.label, "Initial plan");
    d->history[0] = initial;
    d->max_undos = 50;
    return true;
}
bool travel(Document *d, int delta) {
    if (delta < -d->current || delta > d->last - d->current)
        return false;
    int next = d->current + delta;
    Snapshot *step = d->history + next;
    char *s = delta ? assemble_fields(step->data, d->display) : step->json;
    if (!s)
        return false;
    Json *p = parse(s, strlen(s));
    if (!p) {
        if (delta)
            free(s);
        return false;
    }
    if (delta) {
        free(d->history[d->current].json);
        d->history[d->current].json = NULL;
        step->json = s;
    }
    drop(d->schedule_cache);
    d->schedule_cache = NULL;
    drop(d->plan);
    d->plan = p;
    terrain_reset(d);
    d->room_stamp = room_stamp(p);
    d->roof_stamp = roof_stamp(p);
    d->shadow_stamp = shadow_revision(p);
    d->current = next;
    return true;
}
bool dirty(Document *d) {
    return d->history[d->current].revision != d->saved;
}
void mark_saved(Document *d) {
    d->saved = d->history[d->current].revision;
}
static void discard_oldest(Document *d) {
    free_step(d, d->history);
    memmove(d->history, d->history + 1, (size_t)d->last * sizeof(Snapshot));
    d->history[d->last--] = (Snapshot){0};
    d->current--;
}
void history_limit(Document *d, int steps) {
    /* Even with Undo off the current snapshot is needed for save,
       recovery and rollback of a rejected edit. */
    d->max_undos = (int)clamp(steps, 0, STEPS);
    while (d->last > 0 && (d->last > d->max_undos || d->bytes > 64u * 1024u * 1024u)) {
        if (d->current > 0)
            discard_oldest(d);
        else
            free_step(d, &d->history[d->last--]);
    }
}
static bool save_step(Document *d, const char *label) {
    if (d->current < 0 || d->last < d->current || d->last >= COUNT(d->history))
        return false;
    size_t *starts = resize(NULL, sizeof *starts * ((size_t)count(d->plan) + 1));
    Snapshot step = {.json = encode_fields(d->plan, starts)};
    if (!step.json) {
        free(starts);
        travel(d, 0);
        return false;
    }
    HistoryFields display = {0};
    capture_fields(d, &step, &display, starts);
    free(starts);
    Snapshot *current = d->history + d->current;
    bool edit = !same_fields(step.data, current->data), view = !same_fields(display, d->display);
    if (!edit && !view) {
        free_step(d, &step);
        free_fields(d, &display);
        return true;
    }
    free_fields(d, &d->display);
    d->display = display;
    if (view) {
        /* Display changes are part of every saved snapshot, including redo. */
        for (int i = 0; i <= d->last; i++)
            d->history[i].revision = ++d->revision;
    }
    free(current->json);
    current->json = NULL;
    if (!edit) {
        free_fields(d, &step.data);
        current->json = step.json;
    } else {
        while (d->last > d->current)
            free_step(d, &d->history[d->last--]);
        int next = d->current + 1;
        if (next == COUNT(d->history)) {
            discard_oldest(d);
            next = COUNT(d->history) - 1;
        }
        step.revision = ++d->revision;
        snprintf(step.label, sizeof step.label, "%s", label && *label ? label : "Edit plan");
        time_t now = time(NULL);
        const struct tm *local = localtime(&now);
        if (local)
            strftime(step.time_label, sizeof step.time_label, "%H:%M:%S", local);
        d->history[next] = step;
        d->current = d->last = next;
    }
    history_limit(d, d->max_undos);
    return true;
}
bool commit_action(Document *d, const char *label) {
    d->edit_error = NULL;
    drop(d->schedule_cache);
    d->schedule_cache = NULL;
    restack(d->plan);
    remove_duplicate_walls(d->plan);
    normalize_wall_types(d->plan, false, false);
    normalize_openings(d->plan, false);
    prune_roof_links(d->plan);
    normalize_decks(d->plan, false);
    if (room_stamp(d->plan) != d->room_stamp) {
        center_room_tags(d->plan);
        d->room_stamp = room_stamp(d->plan);
    }
    normalize_room_tags(d->plan);
    normalize_cabinets(d->plan);
    normalize_fixtures(d->plan, false);
    normalize_plants(d->plan);
    normalize_cad(d->plan);
    normalize_imports(d->plan, false);
    normalize_trim(d->plan, false);
    normalize_electrical(d->plan, false);
    normalize_mep(d->plan, false);
    if (!sync_foundation(d->plan, false))
        d->edit_error = L"The foundation could not be rebuilt. Check the first-floor walls. The previous plan "
                        L"was restored.";
    else if (roof_stamp(d->plan) != d->roof_stamp && !roof_update(d->plan))
        d->edit_error = L"The roof could not be rebuilt. Check the roof outlines and openings. The previous "
                        L"plan was restored.";
    if (d->edit_error) {
        travel(d, 0);
        return false;
    }
    d->roof_stamp = roof_stamp(d->plan);
    normalize_structure(d->plan, false);
    normalize_stairs(d->plan, false);
    normalize_frames(d->plan, false);
    normalize_schedules(d->plan);
    normalize_layout(d->plan, false);
    normalize_dimensions(d->plan, false);
    normalize_cameras(d->plan, false);
    normalize_solar(d->plan, false);
    normalize_render(d->plan, false);
    site_normalize(d->plan, false);
    terrain_commit(d);
    normalize_living_labels(d->plan);
    normalize_regions(d->plan);
    if (!adopt_finishes(d->plan)) {
        d->edit_error = L"The plan could not include the selected materials. The previous plan was restored.";
        travel(d, 0);
        return false;
    }
    prune_layers(d->plan);
    update_shadows(d);
    if (save_step(d, label))
        return true;
    d->edit_error = L"The edit exceeds the plan size limit. The previous plan was restored.";
    return false;
}
bool commit(Document *d) {
    return commit_action(d, "Edit plan");
}
static void remove_from(Json *a, Json *obj) {
    EACH (a, i)
        if (at(a, i) == obj) {
            remove_at(a, i);
            return;
        }
}

static void copy_fields(Json *dest, Json *source);
static const char *owner_slot(Json *binding, Json *o) {
    const char *key = binding->key;
    size_t n = strlen(id(o));
    if (!key || !n || strncmp(key, id(o), n) || key[n] != ':')
        return NULL;
    const char *slot = key + n + 1;
    return strchr(slot, ':') && (!strchr(slot, '@') || strchr(slot, ':') < strchr(slot, '@')) ? NULL : slot;
}
bool has_paint(Json *p, Json *w) {
    Json *materials = get(p, "materials");
    EACH (materials, i)
        if (owner_slot(at(materials, i), w))
            return true;
    Json *regions = get(p, "wallRegions");
    EACH (regions, i)
        if (is(at(regions, i), "wallId", id(w)))
            return true;
    return false;
}
void copy_finishes(Json *p, Json *o, Json *to) {
    Json *list = get(p, "materials");
    for (int i = count(list) - 1; i >= 0; i--) {
        Json *entry = at(list, i);
        const char *slot = owner_slot(entry, o);
        if (!slot)
            continue;
        char key[768];
        int n = snprintf(key, sizeof key, "%s:%s", id(to), slot);
        if (n > 0 && n < COUNT(key))
            setstr(list, key, str(entry));
    }
}
static void split_finishes(Json *p, Json *w, Json *r, double at0, double length0) {
    if (!has_paint(p, w))
        return;
    copy_finishes(p, w, r);
    Json *regions = get(p, "wallRegions");
    for (int i = count(regions) - 1; i >= 0; i--) {
        Json *o = at(regions, i);
        if (!is(o, "wallId", id(w)))
            continue;
        double from = flag(o, "full") && !get(o, "from") ? 0 : num(o, "s0");
        double to = flag(o, "full") && !get(o, "to") ? length0 : num(o, "s1");
        if (to <= at0)
            continue;
        Json *next = o;
        if (from < at0) {
            next = create(p, "wallRegions", NULL);
            copy_fields(next, o);
            const char *layer = object_layer(p, o, NULL);
            if (layer)
                set_object_layer(p, next, layer);
            setnum(o, "s1", at0);
            unset(o, "to");
            unset(next, "from");
            copy_finishes(p, o, next);
        }
        setnum(next, "s0", fmax(0, from - at0));
        setnum(next, "s1", to - at0);
        setstr(next, "wallId", id(r));
    }
    /* A break at a tee turns room-scoped paint into a whole side. */
    Faces f = detect(p, text(w, "levelId"));
    Json *list = get(p, "materials"), *sides[] = {w, r};
    if (!f.limited)
        for (int k = 0; k < 2; k++) {
            Json *wall0 = sides[k];
            for (int i = count(list) - 1; i >= 0; i--) {
                Json *entry = at(list, i);
                const char *slot = owner_slot(entry, wall0);
                if (!slot || (strncmp(slot, "left@", 5) && strncmp(slot, "right@", 6)))
                    continue;
                bool left = slot[0] == 'l', present = false;
                const char *room = strchr(slot, '@') + 1;
                for (int j = 0; j < f.edges; j++) {
                    Stretch e = f.edge[j];
                    if (e.wall != wall0)
                        continue;
                    int n = left ? e.left : e.right;
                    if (SAME(room, n < 0 ? "outside" : id(f.room[n].tag))) {
                        present = true;
                        break;
                    }
                }
                if (present && shared_side(&f, wall0, left))
                    continue;
                if (present) {
                    char key[768];
                    snprintf(key, sizeof key, "%s:%s", id(wall0), left ? "left" : "right");
                    setstr(list, key, str(entry));
                }
                remove_at(list, i);
            }
        }
    free_faces(&f);
}
static void turn_finish_keys(Json *p, Json *w) {
    Json *mats = get(p, "materials"), *writes = node(OBJECT);
    for (int i = count(mats) - 1; i >= 0; i--) {
        Json *entry = at(mats, i);
        const char *slot = owner_slot(entry, w);
        if (!slot)
            continue;
        const char *other = !strncmp(slot, "left", 4)    ? "right"
                            : !strncmp(slot, "right", 5) ? "left"
                            : SAME(slot, "lower-left")   ? "lower-right"
                            : SAME(slot, "lower-right")  ? "lower-left"
                                                         : NULL;
        if (!other)
            continue;
        const char *suffix = strchr(slot, '@');
        char key[768];
        int n = snprintf(key, sizeof key, "%s:%s%s", id(w), other, suffix ? suffix : "");
        if (n < 0 || n >= COUNT(key))
            continue;
        setstr(writes, key, str(entry));
        remove_at(mats, i);
    }
    merge_fields(mats, writes);
    drop(writes);
}
void reflect_finishes(Json *p, Json *w) {
    Json *regions = get(p, "wallRegions");
    turn_finish_keys(p, w);
    EACH (regions, i) {
        Json *region = at(regions, i);
        if (is(region, "wallId", id(w)))
            setstr(region, "side", is(region, "side", "left") ? "right" : "left");
    }
}
static void erase_materials(Json *p, Json *item) {
    Json *materials = get(p, "materials");
    size_t n = strlen(id(item));
    if (!n)
        return;
    for (int i = count(materials) - 1; i >= 0; i--) {
        const char *key = at(materials, i)->key;
        const char *section = key ? strchr(key, '@') : NULL;
        if (owner_slot(at(materials, i), item) || (section && SAME(section + 1, id(item))))
            remove_at(materials, i);
    }
}
void clear_entity_bindings(Json *p, Json *item) {
    clear_layer(p, item);
    erase_materials(p, item);
}
void erase(Json *p, Json *item) {
    if (!item)
        return;
    clear_entity_bindings(p, item);
    Json *ops = get(p, "openings");
    if (find_id(get(p, "walls"), id(item)) == item) {
        Json *regions = get(p, "wallRegions");
        for (int j = count(regions) - 1; j >= 0; j--)
            if (is(at(regions, j), "wallId", id(item)))
                erase(p, at(regions, j));
        for (int i = count(ops) - 1; i >= 0; i--)
            if (is(at(ops, i), "wallId", id(item))) {
                clear_layer(p, at(ops, i));
                erase_materials(p, at(ops, i));
                remove_at(ops, i);
            }
    }
    if (get(item, "catalogId")) {
        if (cabinet_type(item)) {
            Json *objects = get(p, "objects");
            for (int i = count(objects) - 1; i >= 0; i--)
                if (carries_object(item, at(objects, i)))
                    erase(p, at(objects, i));
        }
        Json *wires = get(p, "wires");
        for (int i = count(wires) - 1; i >= 0; i--) {
            Json *wire = at(wires, i);
            if (is(wire, "from", id(item)) || is(wire, "to", id(item))) {
                clear_layer(p, wire);
                remove_at(wires, i);
            }
        }
    }
    const char *site[] = {"points", "lines", "modifiers", "breaks"};
    for (int j = 0; j < COUNT(site); j++) {
        Json *a = get(get(p, "terrain"), site[j]);
        EACH (a, i)
            if (at(a, i) == item) {
                remove_at(a, i);
                return;
            }
    }
    for (int j = 1; j < COUNT(collections) - 2; j++) {
        Json *a = get(p, collections[j]);
        EACH (a, k)
            if (at(a, k) == item) {
                remove_at(a, k);
                return;
            }
    }
}

static void copy_fields(Json *dest, Json *source) {
    EACH (source, i) {
        Json *field = at(source, i);
        if (!SAME(field->key, "id"))
            put(dest, field->key, copy(field));
    }
}
bool split_wall(Json *p, Json *w, V pos) {
    V a = pt(w, "a"), b = pt(w, "b");
    pos = closest(pos, a, b);
    double s = dist(a, pos);
    if (s < 1 || dist(b, pos) < 1)
        return false;
    Json *ops = get(p, "openings");
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (is(o, "wallId", id(w)) && fabs(num(o, "offset") - s) < num(o, "width") / 2 + 1)
            return false;
    }
    Json *r = create(p, "walls", NULL);
    copy_fields(r, w);
    unset(r, "ifcGuid");
    const char *layer = object_layer(p, w, NULL);
    if (layer)
        set_object_layer(p, r, layer);
    if (get(w, "heightB")) {
        double top = wall_top(w, s);
        setnum(w, "heightB", top);
        setnum(r, "height", top);
    }
    setpt(w, "b", pos);
    setpt(r, "a", pos);
    split_finishes(p, w, r, s, dist(a, b));
    dim_split(p, w, r, s);
    frame_transfer(p, w, r, true);
    Json *trim = get(p, "cornerTrims");
    EACH (trim, i) {
        Json *t = at(trim, i);
        if (is(t, "wallId", id(w)) && is(t, "end", "b"))
            setstr(t, "wallId", id(r));
    }
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (is(o, "wallId", id(w)) && num(o, "offset") > s) {
            setstr(o, "wallId", id(r));
            setnum(o, "offset", num(o, "offset") - s);
        }
    }
    return true;
}
/* Move all references before disposing of a duplicate or joining two runs.
   Distances are measured from the new first endpoint, even on a reversed wall. */
static void switch_flag(Json *o, const char *key) {
    if (flag(o, key))
        unset(o, key);
    else
        setbool(o, key, true);
}
void turn_opening(Json *p, Json *o) {
    switch_flag(o, "hingeAtB");
    switch_flag(o, "swingRight");
    Json *parts = get(get(o, "mulled"), "components");
    EACH (parts, i) {
        Json *c = at(parts, i);
        setnum(c, "x", num(o, "width") - num(c, "x") - num(c, "width"));
        switch_flag(c, "hingeAtB");
        switch_flag(c, "swingRight");
    }
    if (!count(parts))
        return;
    for (int i = 0; i < count(parts) / 2; i++) {
        int j = count(parts) - i - 1;
        Json *tmp = at(parts, i);
        parts->child[i] = parts->child[j];
        parts->child[j] = tmp;
    }
    Json *mat = get(p, "materials"), *writes = node(OBJECT);
    size_t n = strlen(id(o));
    for (int i = count(mat) - 1; i >= 0; i--) {
        Json *m = at(mat, i);
        const char *key = m->key;
        if (!key || strncmp(key, id(o), n) || strncmp(key + n, ":c", 2))
            continue;
        char *end;
        long k = strtol(key + n + 2, &end, 10);
        if (*end != ':' || end == key + n + 2 || k < 0 || k >= count(parts))
            continue;
        char name[768];
        int size = snprintf(name, sizeof name, "%s:c%ld%s", id(o), count(parts) - 1 - k, end);
        if (size > 0 && size < COUNT(name)) {
            setstr(writes, name, str(m));
            remove_at(mat, i);
        }
    }
    merge_fields(mat, writes);
    drop(writes);
}
static void transfer(Json *p, Json *from, Json *to, V origin, V axis) {
    bool reverse = dot(vec(from), axis) < 0;
    frame_transfer(p, from, to, false);
    dim_transfer(p, from, to, origin, axis);
    Json *ops = get(p, "openings");
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!is(o, "wallId", id(from)))
            continue;
        setnum(o, "offset", dot(sub(along(from, num(o, "offset")), origin), axis));
        if (reverse)
            turn_opening(p, o);
        if (from != to)
            setstr(o, "wallId", id(to));
    }
    Json *trim = get(p, "cornerTrims");
    EACH (trim, i) {
        Json *t = at(trim, i);
        if (!is(t, "wallId", id(from)))
            continue;
        if (reverse) {
            if (get(t, "end"))
                setstr(t, "end", is(t, "end", "a") ? "b" : "a");
            if (get(t, "side"))
                setstr(t, "side", is(t, "side", "left") ? "right" : "left");
        }
        if (from != to)
            setstr(t, "wallId", id(to));
    }
    if (from == to)
        return;
    Json *planes = get(p, "roofPlanes");
    EACH (planes, i) {
        Json *r = at(planes, i), *clips = get(r, "clipWalls");
        if (is(r, "returnOf", id(from)))
            setstr(r, "returnOf", id(to));
        bool seen = false;
        for (int j = count(clips) - 1; j >= 0; j--) {
            const char *s = str(at(clips, j));
            if (!SAME(s, id(from)) && !SAME(s, id(to)))
                continue;
            if (seen)
                remove_at(clips, j);
            else if (SAME(s, id(from))) {
                drop(clips->child[j]);
                clips->child[j] = string_value(id(to));
            }
            seen = true;
        }
    }
}
/* When a wall extends, a full-height face still stops at the former joint.
   When a stem slides, only explicitly positioned stops stay fixed in space. */
static void shift_regions(Json *p, Json *from, Json *to, V origin, V axis, double length0, bool joining) {
    Json *regions = get(p, "wallRegions");
    bool reverse = dot(vec(from), axis) < 0;
    double len = length(vec(from));
    double base = dot(sub(pt(from, reverse ? "b" : "a"), origin), axis);
    EACH (regions, i) {
        Json *o = at(regions, i);
        if (!is(o, "wallId", id(from)))
            continue;
        bool full = flag(o, "full");
        double low = full && !get(o, "from") ? 0 : num(o, "s0"),
               high = full && !get(o, "to") ? len : num(o, "s1");
        if (reverse) {
            double tmp = low;
            low = len - high;
            high = len - tmp;
            setstr(o, "side", is(o, "side", "right") ? "left" : "right");
            Json *first = copy(get(o, "from")), *last = copy(get(o, "to"));
            unset(o, "from");
            unset(o, "to");
            if (first)
                put(o, "to", first);
            if (last)
                put(o, "from", last);
        }
        if (joining && full) {
            if (base > .01)
                ensure(o, "from", OBJECT);
            if (base + len < length0 - .01)
                ensure(o, "to", OBJECT);
        }
        if (!full || get(o, "from"))
            setnum(o, "s0", low + base);
        if (!full || get(o, "to"))
            setnum(o, "s1", high + base);
        if (from != to)
            setstr(o, "wallId", id(to));
    }
}
void slide_wall_references(Json *p, Json *w, V start, V end) {
    V axis = unit(sub(end, start));
    dim_transfer(p, w, w, start, axis);
    shift_regions(p, w, w, start, axis, dist(start, end), false);
}
static double wall_end_height(Json *w, bool end) {
    return end ? number(w, "heightB", num(w, "height")) : num(w, "height");
}
static bool same_data(Json *a, Json *b) {
    if (a == b)
        return true;
    if (!a || !b || a->kind != b->kind || count(a) != count(b))
        return false;
    if (a->kind == STRING)
        return SAME(str(a), str(b));
    if (a->kind == NUMBER || a->kind == J_BOOL)
        return a->number == b->number;
    EACH (a, i) {
        Json *x = at(a, i);
        if (!same_data(x, a->kind == OBJECT ? get(b, x->key) : at(b, i)))
            return false;
    }
    return true;
}
void reverse_wall(Json *p, Json *w) {
    V a = pt(w, "a"), b = pt(w, "b"), dir = unit(sub(a, b));
    transfer(p, w, w, b, dir);
    turn_finish_keys(p, w);
    shift_regions(p, w, w, b, dir, dist(a, b), false);
    if (get(w, "heightB")) {
        double h = num(w, "height");
        setnum(w, "height", num(w, "heightB"));
        setnum(w, "heightB", h);
    }
    if (get(w, "typeId"))
        switch_flag(w, "reverseLayers");
    if (get(w, "extSide"))
        setstr(w, "extSide", is(w, "extSide", "left") ? "right" : "left");
    if (is(w, "lock", "end"))
        unset(w, "lock");
    else if (!is(w, "lock", "center"))
        setstr(w, "lock", "end");
    setpt(w, "a", b);
    setpt(w, "b", a);
}
/* Coincident walls in imported plans and copies pasted in place must share
   one host. The midpoint index works for either endpoint order. */
static size_t cell_key(int x, int y, size_t mask) {
    return ((uint32_t)x * 73856093u ^ (uint32_t)y * 19349663u) & mask;
}
static void remove_duplicate_walls(Json *p) {
    Json *walls = get(p, "walls");
    int n = count(walls);
    if (n < 2)
        return;
    size_t cap = 16;
    while (cap < (size_t)n * 2)
        cap *= 2;
    int *slot = resize(NULL, cap * sizeof *slot), *next = resize(NULL, (size_t)n * sizeof *next);
    memset(slot, 0, cap * sizeof *slot);
    bool any = false;
    EACH (walls, i) {
        Json *w = at(walls, i), *same = NULL;
        V a = pt(w, "a"), b = pt(w, "b");
        int x = (int)floor(clamp(a.x + b.x, -1e8, 1e8)), y = (int)floor(clamp(a.y + b.y, -1e8, 1e8));
        for (int dx = -1; dx <= 1 && !same; dx++)
            for (int dy = -1; dy <= 1 && !same; dy++) {
                int index = slot[cell_key(x + dx, y + dy, cap - 1)];
                for (; index; index = next[index - 1]) {
                    Json *t = at(walls, index - 1);
                    if (!is(t, "levelId", text(w, "levelId")))
                        continue;
                    V u = pt(t, "a"), v0 = pt(t, "b");
                    if ((dist(a, u) < .5 && dist(b, v0) < .5) || (dist(a, v0) < .5 && dist(b, u) < .5)) {
                        same = t;
                        break;
                    }
                }
            }
        if (!same) {
            size_t bucket = cell_key(x, y, cap - 1);
            next[i] = slot[bucket];
            slot[bucket] = i + 1;
            continue;
        }
        any = true;
        if (!SAME(id(w), id(same))) {
            V origin = pt(same, "a"), axis = unit(vec(same));
            if (dot(axis, vec(w)) < 0)
                turn_finish_keys(p, w);
            shift_regions(p, w, same, origin, axis, length(vec(same)), false);
            transfer(p, w, same, origin, axis);
            const char *layer = object_layer(p, w, NULL);
            if (layer && !object_layer(p, same, NULL))
                set_object_layer(p, same, layer);
            clear_layer(p, w);
            Json *mats = get(p, "materials");
            for (int j = count(mats) - 1; j >= 0; j--) {
                Json *entry = at(mats, j);
                const char *k = owner_slot(entry, w);
                if (!k)
                    continue;
                char key[768];
                int len = snprintf(key, sizeof key, "%s:%s", id(same), k);
                if (len > 0 && len < COUNT(key) && !get(mats, key))
                    setstr(mats, key, str(entry));
                remove_at(mats, j);
            }
        }
        next[i] = -1;
    }
    if (any) {
        int k = 0;
        for (int i = 0; i < n; i++) {
            if (next[i] < 0)
                drop(at(walls, i));
            else
                walls->child[k++] = at(walls, i);
        }
        walls->n = k;
    }
    free(next);
    free(slot);
}

static bool merge_field(const char *key) {
    static const char *const skip[] = {"id",       "a",         "b",       "height",  "heightB",
                                       "kind",     "lock",      "ifcGuid", "extSide", "reverseLayers",
                                       "typeAuto", "thickness", "typeId"};
    for (int k = 0; k < COUNT(skip); k++)
        if (SAME(key, skip[k]))
            return false;
    return true;
}
static bool wall_compatible(Json *p, Json *a, Json *b) {
    const char *kind = *text(a, "kind") ? text(a, "kind") : "wall";
    if (!SAME(kind, *text(b, "kind") ? text(b, "kind") : "wall") || get(a, "curve") || get(b, "curve") ||
        flag(a, "foundationAuto") || flag(b, "foundationAuto"))
        return false;
    bool auto_type = is(a, "typeAuto", "position") && is(b, "typeAuto", "position");
    if (!auto_type &&
        (fabs(num(a, "thickness") - num(b, "thickness")) > .01 || !is(a, "typeId", text(b, "typeId"))))
        return false;
    if ((get(a, "extSide") && flag(a, "reverseLayers") != is(a, "extSide", "right")) !=
        (get(b, "extSide") && flag(b, "reverseLayers") != is(b, "extSide", "right")))
        return false;
    if (!get(a, "extSide") && !get(b, "extSide") && flag(a, "reverseLayers") != flag(b, "reverseLayers"))
        return false;
    const char *la = object_layer(p, a, NULL), *lb = object_layer(p, b, NULL);
    if (!SAME(la ? la : "", lb ? lb : ""))
        return false;
    EACH (a, i) {
        Json *entry = at(a, i);
        if (merge_field(entry->key) && !same_data(entry, get(b, entry->key)))
            return false;
    }
    EACH (b, i) {
        const char *key = at(b, i)->key;
        if (merge_field(key) && !get(a, key))
            return false;
    }
    return true;
}
static bool wall_paint_slot(const char *key) {
    return key &&
           (SAME(key, "left") || SAME(key, "right") || !strncmp(key, "left@", 5) || !strncmp(key, "right@", 6));
}
/* A room-specific finish can survive a merge. Two different finishes facing
   the same room need a break. Unlabelled rooms share the plain side. */
static bool merge_finishes(Json *p, Json *a, Json *b, bool turn) {
    Json *mats = get(p, "materials");
    bool painted = false;
    EACH (mats, i) {
        Json *entry = at(mats, i);
        const char *slot = owner_slot(entry, a);
        Json *other = b;
        if (!slot) {
            slot = owner_slot(entry, b);
            other = a;
        }
        if (!slot)
            continue;
        if (wall_paint_slot(slot)) {
            painted = true;
            continue;
        }
        if (turn && SAME(slot, "lower-left"))
            slot = "lower-right";
        else if (turn && SAME(slot, "lower-right"))
            slot = "lower-left";
        if (!SAME(str(entry), surface_override(p, other, slot)))
            return false;
    }
    if (!painted)
        return true;
    Faces f = detect(p, text(a, "levelId"));
    bool ok = !f.limited;
    Json *out = node(OBJECT);
    for (int side = 0; side < 2 && ok; side++) {
        const char *name = side ? "right" : "left";
        Json *rooms = node(OBJECT);
        for (int k = 0; k < 2 && ok; k++) {
            Json *w = k ? b : a;
            bool left = (side == 0) != (k && turn);
            const char *own = left ? "left" : "right";
            bool found = false;
            for (int i = 0; i < f.edges; i++) {
                Stretch e = f.edge[i];
                if (e.wall != w)
                    continue;
                int room = left ? e.left : e.right;
                const char *tag = room < 0 ? "outside" : id(f.room[room].tag);
                if (strlen(tag) > 118) {
                    ok = false;
                    break;
                }
                char slot[128];
                snprintf(slot, sizeof slot, "%s@%s", own, tag);
                const char *mat = surface_override(p, w, slot);
                if (get(rooms, tag) && !is(rooms, tag, mat)) {
                    ok = false;
                    break;
                }
                setstr(rooms, tag, mat);
                found = true;
            }
            if (!found) {
                const char *mat = surface_override(p, w, own);
                if (get(rooms, "outside") && !is(rooms, "outside", mat))
                    ok = false;
                setstr(rooms, "outside", mat);
            }
        }
        char key[768];
        const char *base = str(at(rooms, 0));
        EACH (rooms, j)
            if (!SAME(str(at(rooms, j)), base))
                base = "";
        if (!*base && *text(rooms, ""))
            base = text(rooms, "");
        if (*base) {
            int n = snprintf(key, sizeof key, "%s:%s", id(a), name);
            if (n < 0 || n >= COUNT(key))
                ok = false;
            else
                setstr(out, key, base);
        }
        EACH (rooms, j) {
            Json *e = at(rooms, j);
            if (SAME(str(e), base))
                continue;
            if (!*e->key || !*str(e)) {
                ok = false;
                break;
            }
            int n = snprintf(key, sizeof key, "%s:%s@%s", id(a), name, e->key);
            if (n < 0 || n >= COUNT(key)) {
                ok = false;
                break;
            }
            setstr(out, key, str(e));
        }
        drop(rooms);
    }
    if (ok) {
        for (int i = count(mats) - 1; i >= 0; i--)
            if (wall_paint_slot(owner_slot(at(mats, i), a)))
                remove_at(mats, i);
        merge_fields(mats, out);
    }
    free_faces(&f);
    drop(out);
    return ok;
}
static void joint_references(Json *p, Json *a, Json *b, V q) {
    Json *dims = get(p, "dimensions");
    EACH (dims, i) {
        Json *d = at(dims, i), *anchors = get(d, "anchors");
        EACH (anchors, k) {
            Json *an = at(anchors, k);
            if (!is(an, "k", "wend"))
                continue;
            Json *w = is(an, "w", id(a)) ? a : is(an, "w", id(b)) ? b : NULL;
            if (!w || dist(pt(w, text(an, "end")), q) >= .5)
                continue;
            V old = dim_point(d, k);
            if (get(an, "off"))
                old = sub(old, pt(an, "off"));
            double s = dot(sub(old, pt(w, "a")), unit(vec(w)));
            setstr(an, "k", "wpt");
            setnum(an, "s", s);
            unset(an, "end");
        }
    }
    Json *trims = get(p, "cornerTrims"), *walls = get(p, "walls");
    EACH (trims, i) {
        Json *t = at(trims, i);
        Json *w = is(t, "wallId", id(a)) ? a : is(t, "wallId", id(b)) ? b : NULL;
        if (!w || !get(t, "end") || dist(pt(w, text(t, "end")), q) >= .5)
            continue;
        V pos = sub(pt(t, "at"), q);
        unset(t, "end");
        EACH (walls, j) {
            Json *stem = at(walls, j);
            if (stem == a || stem == b || !is(stem, "levelId", text(w, "levelId")))
                continue;
            bool at_a = dist(pt(stem, "a"), q) < .5;
            if (!at_a && dist(pt(stem, "b"), q) >= .5)
                continue;
            V other_end = sub(pt(stem, at_a ? "b" : "a"), q);
            if (cross(vec(a), other_end) * cross(vec(a), pos) <= 0)
                continue;
            setstr(t, "wallId", id(stem));
            setstr(t, "end", at_a ? "a" : "b");
            setstr(t, "side", cross(vec(stem), pos) > 0 ? "left" : "right");
            break;
        }
    }
}
static bool clear_joint(Json *walls, Json *a, Json *b, V p, V dir) {
    int side = 0;
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (o == a || o == b || !is(o, "levelId", text(a, "levelId")))
            continue;
        V x = pt(o, "a"), y = pt(o, "b");
        bool start = dist(p, x) < .5;
        if (!start && dist(p, y) >= .5) {
            if (dist(p, closest(p, x, y)) < .5)
                return false;
            continue;
        }
        double n = cross(dir, sub(start ? y : x, p));
        int next = n > 0 ? 1 : -1;
        if (fabs(n) < .5 || (side && next != side))
            return false;
        side = next;
    }
    return true;
}
/* The kept wall keeps its direction, identity and exterior side. Requests
   are local to a single endpoint, so a manual break elsewhere stays put. */
bool join_wall(Json *p, Json *keep, Json *other) {
    if (!keep || !other || keep == other || !is(keep, "levelId", text(other, "levelId")))
        return false;
    V ka = pt(keep, "a"), kb = pt(keep, "b"), oa = pt(other, "a"), ob = pt(other, "b");
    bool head = dist(ka, oa) < .5 || dist(ka, ob) < .5;
    V q = head ? ka : kb;
    bool from_a = dist(q, oa) < .5;
    if (!from_a && dist(q, ob) >= .5)
        return false;
    V other_end = from_a ? ob : oa;
    V out = unit(sub(q, head ? kb : ka));
    double l1 = dist(ka, kb), l2 = dist(oa, ob);
    if (l1 < 1 || l2 < 1 || dot(out, unit(sub(other_end, q))) < 1 - 1e-6 ||
        fabs(cross(out, sub(other_end, q))) > .25)
        return false;
    double left = wall_end_height(keep, head), right = wall_end_height(other, from_a);
    double mid = wall_end_height(keep, !head);
    if (fabs(mid - wall_end_height(other, !from_a)) > .01 ||
        fabs(left + (right - left) * l1 / (l1 + l2) - mid) > .01)
        return false;
    V a = head ? other_end : ka, b = head ? kb : other_end, axis = unit(sub(b, a));
    bool turn = dot(vec(other), axis) < 0;
    Json *walls = get(p, "walls");
    if (!wall_compatible(p, keep, other) || !clear_joint(walls, keep, other, q, out) ||
        !merge_finishes(p, keep, other, turn))
        return false;
    joint_references(p, keep, other, q);
    shift_regions(p, keep, keep, a, axis, dist(a, b), true);
    shift_regions(p, other, keep, a, axis, dist(a, b), true);
    transfer(p, keep, keep, a, axis);
    transfer(p, other, keep, a, axis);
    setpt(keep, "a", a);
    setpt(keep, "b", b);
    setnum(keep, "height", head ? right : left);
    if (fabs(right - left) > .01)
        setnum(keep, "heightB", head ? left : right);
    else
        unset(keep, "heightB");
    if (!get(other, "typeAuto"))
        unset(keep, "typeAuto");
    else if (is(keep, "typeAuto", "position") && !is(other, "typeAuto", "position"))
        setstr(keep, "typeAuto", text(other, "typeAuto"));
    if (!get(keep, "ifcGuid") && get(other, "ifcGuid"))
        setstr(keep, "ifcGuid", text(other, "ifcGuid"));
    clear_layer(p, other);
    erase_materials(p, other);
    remove_from(walls, other);
    return true;
}
static Json *join_end(Json *p, Json *w, V q, bool keep_new, bool *merged) {
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *other = at(walls, i);
        if (w == other || !is(w, "levelId", text(other, "levelId")) ||
            (dist(pt(other, "a"), q) >= .5 && dist(pt(other, "b"), q) >= .5))
            continue;
        Json *keep = keep_new ? w : other;
        if (join_wall(p, keep, keep_new ? other : w)) {
            if (merged)
                *merged = true;
            return keep;
        }
    }
    return w;
}
Json *wall_add(Json *p, const char *level, V a, V b, double thickness, const char *kind) {
    return wall_with(p, level, a, b, thickness, kind, NULL);
}
typedef struct {
    double pos;
    int change, side;
} WallCut;
static int by_position(const void *a, const void *b) {
    double d = ((const WallCut *)a)->pos - ((const WallCut *)b)->pos;
    return (d > 0) - (d < 0);
}
static void replace_dividers(Json *p, const char *level, V a, V b, V axis) {
    Json *walls = get(p, "walls");
    for (int k = 0; k < 2; k++) {
        V cut = k ? a : b;
        for (int i = count(walls) - 1; i >= 0; i--) {
            Json *w = at(walls, i);
            if (!is(w, "kind", "divider") || !is(w, "levelId", level))
                continue;
            V x = pt(w, "a"), y = pt(w, "b");
            if (fabs(cross(axis, sub(x, a))) >= .5 || fabs(cross(axis, sub(y, a))) >= .5)
                continue;
            if (dist(cut, closest(cut, x, y)) < .5)
                split_wall(p, w, cut);
        }
    }
    for (int i = count(walls) - 1; i >= 0; i--) {
        Json *w = at(walls, i);
        if (is(w, "kind", "divider") && is(w, "levelId", level) &&
            dist(pt(w, "a"), closest(pt(w, "a"), a, b)) < .5 &&
            dist(pt(w, "b"), closest(pt(w, "b"), a, b)) < .5)
            erase(p, w);
    }
}
FreeWallInterval *wall_spans(Json *p, const char *level, V a, V b, bool skip_auto, Json **cover, int *size) {
    Json *walls = get(p, "walls");
    double len = dist(a, b);
    V axis = unit(sub(b, a));
    /* Sweep the new segment once. Occupied intervals mask all kinds of
       wall. A real crossing introduces a cut, a stem ending here does not. */
    int existing = count(walls);
    WallCut *cuts = resize(NULL, ((size_t)existing * 2 + 2) * sizeof *cuts);
    int n = 0;
    cuts[n++] = (WallCut){0, 0};
    cuts[n++] = (WallCut){len, 0};
    Json *covered = NULL;
    for (int i = 0; i < existing; i++) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", level) || (skip_auto && flag(w, "foundationAuto")))
            continue;
        V x = sub(pt(w, "a"), a), y = sub(pt(w, "b"), a);
        double dx = cross(axis, x), dy = cross(axis, y);
        if (fabs(dx) < .5 && fabs(dy) < .5) {
            double s = dot(x, axis), t = dot(y, axis);
            double lo = fmax(0, fmin(s, t)), hi = fmin(len, fmax(s, t));
            if (hi - lo >= .5) {
                if (!covered || (lo <= len * .5 && hi >= len * .5))
                    covered = w;
                cuts[n++] = (WallCut){lo, 1};
                cuts[n++] = (WallCut){hi, -1};
            }
        } else if ((dx > .5 && dy < -.5) || (dx < -.5 && dy > .5)) {
            double t = dot(axis, add(x, mul(sub(y, x), dx / (dx - dy))));
            if (t >= 1 && t <= len - 1 && split_wall(p, w, add(a, mul(axis, t))))
                cuts[n++] = (WallCut){t, 0};
        } else if (skip_auto && (fabs(dx) < .05 || fabs(dy) < .05)) {
            // A manual crossing may already be split into two stems.
            bool first = fabs(dx) < .05;
            double t = dot(axis, first ? x : y);
            if (t >= 1 && t <= len - 1)
                cuts[n++] = (WallCut){t, 0, (first ? dy : dx) > 0 ? 1 : -1};
        }
    }
    qsort(cuts, n, sizeof *cuts, by_position);
    int depth = 0, kept = 0;
    for (int i = 0; i < n; i++) {
        if (cuts[i].side) {
            int j = i + 1;
            bool opposite = false;
            while (j < n && cuts[j].pos - cuts[i].pos < .05) {
                if (cuts[j].side == -cuts[i].side)
                    opposite = true;
                j++;
            }
            if (!opposite)
                continue;
        }
        cuts[kept++] = cuts[i];
    }
    FreeWallInterval *spans = resize(NULL, (size_t)kept * sizeof *spans);
    int count0 = 0;
    for (int i = 0; i + 1 < kept; i++) {
        depth += cuts[i].change;
        if (!depth && cuts[i + 1].pos - cuts[i].pos >= 1 - 1e-7)
            spans[count0++] = (FreeWallInterval){cuts[i].pos, cuts[i + 1].pos};
    }
    free(cuts);
    if (cover)
        *cover = covered;
    *size = count0;
    return spans;
}
Json *wall_with(Json *p, const char *level, V a, V b, double thickness, const char *kind, Json *attributes) {
    return wall_insert(p, level, a, b, thickness, kind, attributes, true);
}
/* Importers must keep adjoining walls distinct and detect fully overlapped records. */
Json *wall_insert(Json *p, const char *level, V a, V b, double thickness, const char *kind, Json *attributes,
                  bool interactive) {
    Json *l = find_id(get(p, "levels"), level);
    double len = dist(a, b);
    if (!l || len < 1 || thickness <= 0 || !isfinite(len + thickness))
        return NULL;
    double height = number(attributes, "height", SAME(kind, "half") ? 42 : num(l, "height"));
    double finish = number(attributes, "heightB", height);
    if (SAME(kind, "half"))
        kind = "wall";
    V axis = unit(sub(b, a));
    if (!SAME(kind, "divider"))
        replace_dividers(p, level, a, b, axis);
    Json *covered = NULL, *first = NULL;
    int n;
    FreeWallInterval *spans = wall_spans(p, level, a, b, false, &covered, &n);
    bool merge =
        interactive && option(settings(p), "autoMergeCollinearWalls", true) && !get(attributes, "curve");
    for (int i = 0; i < n; i++) {
        double x = spans[i].start, y = spans[i].end;
        V start = x <= 0 ? a : add(a, mul(axis, x)), end = y >= len ? b : add(a, mul(axis, y));
        Json *w = create(p, "walls", level);
        if (attributes)
            copy_fields(w, attributes);
        setpt(w, "a", start);
        setpt(w, "b", end);
        setnum(w, "height", height + (finish - height) * x / len);
        setnum(w, "thickness", thickness);
        if (fabs((finish - height) * (y - x) / len) > .01)
            setnum(w, "heightB", height + (finish - height) * y / len);
        else
            unset(w, "heightB");
        if (!SAME(kind, "wall"))
            setstr(w, "kind", kind);
        if (merge) {
            bool joined = false;
            w = join_end(p, w, start, false, &joined);
            w = join_end(p, w, end, joined, NULL);
        }
        if (!first)
            first = w;
    }
    free(spans);
    return first || !interactive ? first : covered;
}

typedef struct {
    double lo, hi;
} Interval;
static int cmp_interval(const void *a, const void *b) {
    double d = ((const Interval *)a)->lo - ((const Interval *)b)->lo;
    return (d > 0) - (d < 0);
}
void wall_stretch(Json *p, Json *w, double want, double *lo, double *hi) {
    V a = pt(w, "a"), b = pt(w, "b");
    Json *walls = get(p, "walls");
    double len = dist(a, b), s0 = 0, s1 = len;
    EACH (walls, i) {
        Json *t = at(walls, i);
        if (t == w || !is(t, "levelId", text(w, "levelId")))
            continue;
        for (int k = 0; k < 2; k++) {
            V q = pt(t, k ? "b" : "a");
            if (dist(q, closest(q, a, b)) >= .5)
                continue;
            double s = dot(sub(q, a), unit(sub(b, a)));
            if (s <= .5 || s >= len - .5)
                continue;
            if (s < want)
                s0 = fmax(s0, s);
            else
                s1 = fmin(s1, s);
        }
    }
    *lo = s0;
    *hi = s1;
}
void opening_span(Json *p, Json *w, double want, double *lo, double *hi) {
    double s0, s1;
    wall_stretch(p, w, want, &s0, &s1);
    double margin = fmin(num(w, "thickness") * .5 + 1, (s1 - s0) / 4);
    *lo = s0 + margin;
    *hi = s1 - margin;
}
bool place_opening(Json *p, Json *w, Json *o, double want) {
    if (!w || !o || is(w, "kind", "divider") || is(w, "kind", "slab-footing") || is(w, "kind", "railing") ||
        is(w, "kind", "deck-railing"))
        return false;
    double width = num(o, "width"), sill = num(o, "sill"), height = num(o, "height");
    if (width <= 0 || height <= 0 || sill < 0 ||
        sill + height > fmax(num(w, "height"), num(w, "heightB")) + .01)
        return false;
    Json *ops = get(p, "openings");
    double start, end, best = INFINITY;
    opening_span(p, w, want, &start, &end);
    start += width / 2;
    end -= width / 2;
    double h0 = num(w, "height"), h1 = number(w, "heightB", h0);
    if (fabs(h1 - h0) > .00001) {
        double threshold = (sill + height - h0) * length(vec(w)) / (h1 - h0);
        if (h1 > h0)
            start = fmax(start, threshold + width / 2);
        else
            end = fmin(end, threshold - width / 2);
    }
    if (start > end + 1e-6)
        return false;
    Interval *blocked = resize(NULL, ((size_t)count(ops) + 1) * sizeof(Interval));
    int n = 0;
    EACH (ops, i) {
        Json *t = at(ops, i);
        if (t == o || (*id(o) && is(t, "id", id(o))) || !is(t, "wallId", id(w)))
            continue;
        double center = num(t, "offset"), r = (num(t, "width") + width) / 2 + 2;
        blocked[n++] = (Interval){center - r, center + r};
    }
    qsort(blocked, (size_t)n, sizeof(Interval), cmp_interval);
    blocked[n] = (Interval){end, end};
    for (int i = 0; i <= n && start <= end + 1e-6; i++) {
        double hi = fmin(end, blocked[i].lo);
        if (hi >= start - 1e-6) {
            double candidate = clamp(want, start, hi);
            if (fabs(candidate - want) < fabs(best - want))
                best = candidate;
        }
        start = fmax(start, blocked[i].hi);
    }
    free(blocked);
    if (!isfinite(best))
        return false;
    setstr(o, "wallId", id(w));
    setnum(o, "offset", best);
    return true;
}
Json *add_level(Json *p, Json *from, bool basement) {
    Json *levels = get(p, "levels");
    if (count(levels) >= 256)
        return NULL;
    Json *l = create(p, "levels", NULL);
    char name[48];
    snprintf(name, sizeof name, "Floor %d", count(levels) - (is(at(levels, 0), "kind", "basement") ? 1 : 0));
    setstr(l, "name", basement ? "Basement" : name);
    setstr(l, "kind", basement ? "basement" : "floor");
    setnum(l, "height", num(settings(p), "ceilingHeight"));
    setnum(l, "floorThickness", num(settings(p), "floorThickness"));
    if (basement) {
        memmove(levels->child + 1, levels->child, (size_t)(count(levels) - 1) * sizeof(Json *));
        levels->child[0] = l;
        Json *foundation = get(p, "foundation");
        setstr(foundation, "type", "basement");
        setstr(foundation, "levelId", id(l));
        setbool(foundation, "built", true);
        setbool(foundation, "auto", false);
        setnum(foundation, "basementHeight", num(l, "height"));
    }
    restack(p);
    if (from)
        derive_walls(p, from, l, basement);
    return l;
}
double ring_area(const V *q, int n) {
    double a = 0;
    for (int i = 0; i < n; i++)
        a += cross(q[i], q[(i + 1) % n]);
    return a * .5;
}
static bool simple_outline(const V *q, int n);
/* One flag per outline edge. Ignore duplicate, fractional and stale indices. */
bool *edge_flags(Json *indices, int n) {
    if (n <= 0)
        return NULL;
    bool *flags = resize(NULL, (size_t)n * sizeof *flags);
    memset(flags, 0, (size_t)n * sizeof *flags);
    if (indices && indices->kind == ARRAY)
        EACH (indices, i) {
            Json *value = at(indices, i);
            if (value->kind == NUMBER && value->number >= 0 && value->number < n &&
                floor(value->number) == value->number)
                flags[(int)value->number] = true;
        }
    return flags;
}
bool normalize_outline(Json *pts) {
    int n = count(pts);
    if (!pts || pts->kind != ARRAY || n < 3 || n > 2048)
        return false;
    V *q = resize(NULL, (size_t)n * sizeof(V));
    for (int i = 0; i < n; i++)
        q[i] = xy(at(pts, i));
    bool reverse = ring_area(q, n) < 0;
    if (reverse)
        for (int i = 0; i < n / 2; i++) {
            V t = q[i];
            q[i] = q[n - i - 1];
            q[n - i - 1] = t;
        }
    bool ok = simple_outline(q, n);
    if (reverse && ok)
        for (int i = 0; i < n / 2; i++) {
            Json *t = pts->child[i];
            pts->child[i] = pts->child[n - i - 1];
            pts->child[n - i - 1] = t;
        }
    free(q);
    return ok;
}
static bool simple_outline(const V *q, int n) {
    if (n < 3 || ring_area(q, n) < 1)
        return false;
    for (int i = 0; i < n; i++) {
        V a = q[i], b = q[(i + 1) % n], u = sub(b, a);
        if (length(u) < .01)
            return false;
        for (int j = i + 2; j < n; j++) {
            if (i == 0 && j == n - 1)
                continue;
            V c = q[j], d = q[(j + 1) % n], v0 = sub(d, c);
            double den = cross(u, v0);
            if (fabs(den) < 1e-8) {
                if (dist(c, closest(c, a, b)) < .001 || dist(d, closest(d, a, b)) < .001 ||
                    dist(a, closest(a, c, d)) < .001 || dist(b, closest(b, c, d)) < .001)
                    return false;
            } else {
                double s = cross(sub(c, a), v0) / den, t = cross(sub(c, a), u) / den;
                if (s >= 0 && s <= 1 && t >= 0 && t <= 1)
                    return false;
            }
        }
    }
    return true;
}

static void renumber(Json *p) {
    Json *levels = get(p, "levels");
    int value = 0;
    EACH (levels, i) {
        Json *level = at(levels, i);
        if (!is(level, "kind", "floor"))
            continue;
        value++;
        const char *name = text(level, "name");
        if (strncmp(name, "Floor ", 6) || !name[6] || name[6 + strspn(name + 6, "0123456789")])
            continue;
        char buf[40];
        snprintf(buf, sizeof buf, "Floor %d", value);
        setstr(level, "name", buf);
    }
    restack(p);
}
bool can_exchange_levels(Json *p, int first, int second) {
    Json *levels = get(p, "levels");
    return first != second && is(at(levels, first), "kind", "floor") && is(at(levels, second), "kind", "floor");
}
bool exchange_levels(Json *p, int first, int second) {
    if (!can_exchange_levels(p, first, second))
        return false;
    Json *a = get(p, "levels"), *l = at(a, first), *r = at(a, second);
    a->child[first] = r;
    a->child[second] = l;
    renumber(p);
    return true;
}
Json *new_floor(Json *p, int index, Json *from, Json *options) {
    Json *a = get(p, "levels"), *current = at(a, index);
    if (index < 0 || index > count(a) || (current && !is(current, "kind", "floor")))
        return NULL;
    Json *l = add_level(p, NULL, false);
    if (!l)
        return NULL;
    if (current) {
        memmove(a->child + index + 1, a->child + index, (size_t)(a->n - index - 1) * sizeof(Json *));
        a->child[index] = l;
    }
    if (*text(options, "name"))
        setstr(l, "name", text(options, "name"));
    if (num(options, "height") > 0)
        setnum(l, "height", num(options, "height"));
    if (num(options, "floorThickness") > 0)
        setnum(l, "floorThickness", num(options, "floorThickness"));
    renumber(p);
    if (from)
        derive_walls(p, from, l, false);
    return l;
}
bool insert_level(Json *p, int index) {
    Json *l = at(get(p, "levels"), index);
    return l && new_floor(p, index, l, NULL);
}
bool can_delete_level(Json *p, Json *l) {
    Json *a = get(p, "levels");
    if (!l || count(a) < 2)
        return false;
    int floors = 0;
    bool present = false;
    EACH (a, i) {
        present |= at(a, i) == l;
        if (is(at(a, i), "kind", "floor"))
            floors++;
    }
    return present && (!is(l, "kind", "floor") || floors > 1);
}
bool delete_level(Json *p, int index) {
    Json *a = get(p, "levels"), *l = at(a, index);
    if (!can_delete_level(p, l))
        return false;
    const char *level = id(l);
    /* Leave unrelated feature arrays alone, including layout sheets and assets. */
    EACH (p, i) {
        Json *arr = at(p, i);
        if (arr == a || arr->kind != ARRAY)
            continue;
        for (int j = count(arr) - 1; j >= 0; j--) {
            Json *o = at(arr, j);
            if (!is(o, "levelId", level))
                continue;
            clear_layer(p, o);
            erase_materials(p, o);
            if (SAME(arr->key, "walls") || SAME(arr->key, "objects"))
                erase(p, o);
            else
                remove_at(arr, j);
        }
    }
    Json *f = get(p, "foundation");
    if (is(f, "levelId", level)) {
        setbool(f, "built", false);
        setbool(f, "auto", false);
        unset(f, "levelId");
        if (option(f, "gradeAuto", true))
            unset(settings(p), "grade");
    }
    remove_at(a, index);
    renumber(p);
    return true;
}
static Json *main_layer(Json *type) {
    Json *layers = get(type, "layers");
    return at(layers, (int)clamp(num(type, "main"), 0, count(layers) - 1));
}
static bool wall_type_named(Json *types, const char *want) {
    EACH (types, i)
        if (!_stricmp(text(at(types, i), "name"), want))
            return true;
    return false;
}
Json *sized_wall_type(Json *p, Json *type, double width) {
    double now = type_width(type);
    if (!type || !isfinite(width) || width <= 0 || width > 1200 || fabs(width - now) <= .001)
        return type;
    Json *types = get(p, "wallTypes"), *base = main_layer(type);
    if (!base)
        return type;
    double adjusted = fmax(.0625, round((num(base, "thickness") + width - now) * 10000) / 10000);
    if (fabs(adjusted - num(base, "thickness")) < .00001)
        return type;
    Json *candidate = copy(type);
    setnum(main_layer(candidate), "thickness", adjusted);
    EACH (types, i) {
        Json *t = at(types, i);
        if (num(t, "main") == num(candidate, "main") && is(t, "use", text(candidate, "use")) &&
            same_data(get(t, "layers"), get(candidate, "layers"))) {
            drop(candidate);
            return t;
        }
    }
    if (count(types) >= MAX_WALL_TYPES) {
        drop(candidate);
        return NULL;
    }
    char root[256], measure[64], title[384];
    snprintf(root, sizeof root, "%s", text(type, "name"));
    char *size = strrchr(root, '(');
    if (size && size > root && size[-1] == ' ' && root[strlen(root) - 1] == ')')
        size[-1] = 0;
    plan_length(measure, type_width(candidate), p);
    snprintf(title, sizeof title, "%s (%s)", root, measure);
    for (int k = 2; wall_type_named(types, title); k++)
        snprintf(title, sizeof title, "%s (%s) %d", root, measure, k);
    Json *out = create(p, "wallTypes", NULL);
    copy_fields(out, candidate);
    setstr(out, "name", title);
    drop(candidate);
    return out;
}

bool apply_wall_type(Json *p, Json *w, Json *type) {
    if (!w || !get(w, "a") || !get(w, "thickness") || !type || is(w, "kind", "divider"))
        return false;
    Json *layers = get(type, "layers");
    double width = 0;
    EACH (layers, i)
        width += num(at(layers, i), "thickness");
    if (width <= 0 || width > 1000)
        return false;
    setnum(w, "thickness", width);
    setstr(w, "typeId", id(type));
    EACH (w, i)
        if (SAME(at(w, i)->key, "typeAuto")) {
            remove_at(w, i);
            break;
        }
    Faces faces = detect(p, text(w, "levelId"));
    orient_wall_layers(p, w, &faces);
    free_faces(&faces);
    return true;
}
