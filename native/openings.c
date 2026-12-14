#include "desktop.h"

/* The document stores a mulled unit as one cut in the wall. Material keys
   continue to address each of its components independently. */
static int compare_openings(const void *a, const void *b) {
    double d = num(*(Json *const *)a, "offset") - num(*(Json *const *)b, "offset");
    return (d > 0) - (d < 0);
}
static void move_finish(Json *materials, const char *from, const char *to) {
    size_t start = strlen(from);
    Json *pending = node(OBJECT);
    for (int i = count(materials) - 1; i >= 0; i--) {
        Json *v0 = at(materials, i);
        if (!v0->key || strncmp(v0->key, from, start) || v0->key[start] != ':')
            continue;
        size_t size = strlen(to) + strlen(v0->key + start) + 1;
        char *key = resize(NULL, size);
        snprintf(key, size, "%s%s", to, v0->key + start);
        put(pending, key, copy(v0));
        free(key);
        remove_at(materials, i);
    }
    merge_fields(materials, pending);
    drop(pending);
}
static void layout_unit(Json *o) {
    Json *a = property(o, "mulled.components");
    double x = 0, lo = 1e8, hi = 0;
    bool doors = false;
    EACH (a, i) {
        Json *c = at(a, i);
        setnum(c, "x", x);
        x += num(c, "width") + 2;
        lo = fmin(lo, num(c, "sill"));
        hi = fmax(hi, num(c, "sill") + num(c, "height"));
        doors |= is(c, "kind", "door");
    }
    setnum(o, "width", x - 2);
    setnum(o, "height", hi - lo);
    setnum(o, "sill", lo);
    setstr(o, "kind", doors ? "door" : "window");
}
/* A new opening stores its placement and size. Optional properties keep
   following the family's settings until an individual property is changed. */
typedef struct {
    const char *key, *label, *style, *families;
    double width, height, sill;
} OpeningType;
enum {
    INT_DOOR,
    EXT_DOOR,
    DOORWAY_TYPE,
    INT_SLIDER,
    EXT_SLIDER,
    POCKET_TYPE,
    BIFOLD_TYPE,
    GARAGE_TYPE,
    FIXED_TYPE,
    BARN_TYPE,
    SHOWER_TYPE,
    WIN_TYPE,
    PASS_TYPE,
    NICHE_TYPE,
    BAY_TYPE,
    BOX_TYPE,
    BOW_TYPE
};
static const OpeningType types[] = {
    {"door-interior", "Interior Door", "hinged", "hinged|double", 32, 80, 0},
    {"door-exterior", "Exterior Door", "door-half-lite", "hinged|double|entry", 36, 80, 0},
    {"doorway", "Doorway", "cased-opening", "cased|wrapped", 36, 80, 0},
    {"sliding-interior", "Interior Sliding Door", "door-bypass", "bypass|sliding", 60, 80, 0},
    {"sliding-exterior", "Exterior Sliding Door", "door-sliding-2", "sliding|bypass", 72, 80, 0},
    {"pocket", "Pocket Door", "door-pocket", "pocket", 32, 80, 0},
    {"bifold", "Bifold Door", "door-bifold-2", "bifold", 30, 80, 0},
    {"garage", "Garage Door", "door-garage-16", "garage", 192, 84, 0},
    {"fixed", "Fixed Door", "door-fixed", "fixed-door", 14, 80, 0},
    {"barn", "Barn Door", "door-barn", "barn", 36, 84, 0},
    {"shower", "Shower Door", "door-shower", "shower", 30, 76, 0},
    {"window", "Window", "double-hung",
     "double-hung|single-hung|win-fixed|casement|awning|hopper|win-sliding|shaped|garden", 36, 48, 32},
    {"pass-through", "Pass-Through", "opening-pass-through", "pass-through", 48, 40, 36},
    {"niche", "Wall Niche", "window-niche", "niche", 24, 36, 40},
    {"bay", "Bay Window", "window-bay", "bay", 72, 54, 20},
    {"box", "Box Window", "window-box", "box", 50, 48, 24},
    {"bow", "Bow Window", "window-bow", "bow", 96, 54, 20}};
static bool listed(const char *choices, const char *name) {
    if (!*name)
        return false;
    while (*choices) {
        size_t n = strcspn(choices, "|");
        if (strncmp(choices, name, n) == 0 && !name[n])
            return true;
        choices += n;
        if (*choices)
            choices++;
    }
    return false;
}
static int family_type(Json *style, bool exterior) {
    const char *family = text(style, "family");
    if (listed("hinged|double|entry", family))
        return exterior ? EXT_DOOR : INT_DOOR;
    if (listed("sliding|bypass", family))
        return exterior ? EXT_SLIDER : INT_SLIDER;
    for (int i = 0; i < COUNT(types); i++)
        if (listed(types[i].families, family))
            return i;
    return WIN_TYPE;
}
static Json *stored_type(Json *p, int type) {
    return get(get(settings(p), "openingDefaults"), types[type].key);
}
static void check_choices(Json *o, const char *key, const char *values) {
    if (get(o, key) && !listed(values, text(o, key)))
        unset(o, key);
}
static void validate_options(Json *o) {
    static const struct {
        const char *name;
        double lo, hi;
        bool integer;
    } ranges[] = {{"openAngle", 0, 180},     {"openPct", 0, 100},
                  {"bayDepth", 4, 48},       {"bowSections", 2, 12, true},
                  {"bayAngle", 15, 90},      {"nicheDepth", 1, 24},
                  {"thickness", .25, 4},     {"undercut", 0, 12},
                  {"uFactor", 0, 2},         {"shgc", 0, 1},
                  {"frameWidth", .5, 6},     {"sashWidth", .5, 6},
                  {"liteCols", 1, 12, true}, {"liteRows", 1, 12, true},
                  {"muntinWidth", .25, 3},   {"bottomSash", 20, 80},
                  {"roSide", 0, 12},         {"roTop", 0, 12},
                  {"roBottom", 0, 12},       {"trimmers", 0, 4, true},
                  {"kings", 0, 4, true}};
    for (int i = 0; i < COUNT(ranges); i++) {
        const char *key = ranges[i].name;
        Json *v0 = get(o, key);
        if (!v0)
            continue;
        if (v0->kind != NUMBER || !isfinite(v0->number))
            unset(o, key);
        else {
            double z = clamp(v0->number, ranges[i].lo, ranges[i].hi);
            if (ranges[i].integer)
                z = round(z);
            if (z != v0->number)
                setnum(o, key, z);
        }
    }
    const char *bool_keys[] = {"garageWindows", "reverseSides",    "showOpen2d", "showOpen3d",
                               "swingBoth",     "swingFromCenter", "tempered",   "fireDoor",
                               "egress",        "topSashOnly",     "swingRight", "hingeAtB"};
    for (int i = 0; i < COUNT(bool_keys); i++) {
        Json *v0 = get(o, bool_keys[i]);
        if (v0 && v0->kind != J_BOOL)
            unset(o, bool_keys[i]);
    }
    const char *groups[] = {"arch", "casing", "lintel", "treatment", "shutters"};
    for (int i = 0; i < COUNT(groups); i++) {
        Json *v0 = get(o, groups[i]);
        if (v0 && v0->kind != OBJECT)
            unset(o, groups[i]);
    }
    Json *arch = get(o, "arch");
    if (arch && !listed("none|round|elliptical|segment|gothic|tudor", text(arch, "type")))
        unset(o, "arch");
    else if (num(arch, "rise") < 0)
        setnum(arch, "rise", 0);
    check_choices(o, "lites", "none|colonial|prairie|craftsman|diamond");
    check_choices(o, "sillTrim", "auto|none|stool-apron|exterior|both");
    check_choices(o, "glass", "clear|frosted|tinted");
    check_choices(o, "hardware", "nickel|chrome|black|bronze|brass|stainless|galvanized");
    check_choices(o, "bayCenter", "fixed|double-hung|single-hung|casement|awning");
    check_choices(o, "baySides", "fixed|double-hung|single-hung|casement|awning");
    check_choices(o, "bayLabel", "single|components|none");
    check_choices(o, "pairSwing", "both|left|right");
    check_choices(o, "opaqueGlass", "auto|opaque|transparent");
    check_choices(o, "location", "interior|exterior");
    check_choices(o, "doorPanels", "auto|single|double");
    check_choices(o, "topEdge", "auto|show|hide");
    check_choices(o, "headerSize", "2x4|2x6|2x8|2x10|2x12");
    unset(o, "mullL");
    unset(o, "mullR");
}
static void migrate_type(Json *s, const char *key, Json *size, bool window) {
    Json *d = put(ensure(s, "openingDefaults", OBJECT), key, node(OBJECT));
    setnum(d, "width", number(size, "width", 36));
    setnum(d, "height", number(size, "height", window ? 48 : 80));
    if (window)
        setnum(d, "sill", number(size, "sill", 32));
}
void normalize_openings(Json *p, bool loading) {
    Json *s = settings(p), *all = get(s, "openingDefaults");
    if (all && all->kind != OBJECT) {
        unset(s, "openingDefaults");
        all = NULL;
    }
    if (loading && !all) {
        Json *door = get(s, "door"), *win = get(s, "window");
        if (number(door, "width", 36) != 36 || number(door, "height", 80) != 80) {
            migrate_type(s, "door-interior", door, false);
            migrate_type(s, "door-exterior", door, false);
        }
        if (number(win, "width", 36) != 36 || number(win, "height", 48) != 48 || number(win, "sill", 32) != 32)
            migrate_type(s, "window", win, true);
        all = get(s, "openingDefaults");
    }
    for (int i = count(all) - 1; i >= 0; i--) {
        Json *d = at(all, i);
        bool known = false;
        for (int j = 0; j < COUNT(types); j++)
            if (SAME(types[j].key, d->key)) {
                known = true;
                break;
            }
        if (!known || d->kind != OBJECT)
            remove_at(all, i);
        else
            validate_options(d);
    }
    Json *ops = get(p, "openings"), *mats = get(p, "materials");
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (is(o, "style", "opening-pass-through") && is(o, "kind", "opening"))
            setstr(o, "kind", "window");
        if (loading && *id(o) && strlen(id(o)) < 900) {
            char k[1024];
            snprintf(k, sizeof k, "%s:trim", id(o));
            Json *trim = get(mats, k);
            if (trim) {
                const char *slots[] = {"casing", "frame"};
                for (int j = 0; j < (is(o, "kind", "window") ? 1 : 2); j++) {
                    snprintf(k, sizeof k, "%s:%s", id(o), slots[j]);
                    if (!get(mats, k))
                        put(mats, k, copy(trim));
                }
            }
        }
        if (count(o) > 6)
            validate_options(o);
        if (!get(o, "mulled"))
            continue;
        Json *parts = property(o, "mulled.components");
        if (parts && parts->kind == ARRAY && count(parts) <= 200) {
            for (int k = count(parts) - 1; k >= 0; k--) {
                Json *part = at(parts, k);
                if (!listed("door|window|opening", text(part, "kind")) || num(part, "width") <= 0 ||
                    num(part, "height") <= 0 || num(part, "sill") < 0)
                    remove_at(parts, k);
                else {
                    unset(part, "mulled");
                    validate_options(part);
                }
            }
            if (count(parts) >= 2) {
                layout_unit(o);
                continue;
            }
        }
        unset(o, "mulled");
    }
    refit_openings(p);
}
static const char *dynamic_options[] = {
    "casing",          "sillTrim",    "lites",     "glass",       "hardware",     "openAngle",   "openPct",
    "showOpen2d",      "showOpen3d",  "thickness", "undercut",    "doorPanels",   "swingBoth",   "pairSwing",
    "swingFromCenter", "opaqueGlass", "topEdge",   "lintel",      "shutters",     "treatment",   "frameWidth",
    "sashWidth",       "liteCols",    "liteRows",  "muntinWidth", "topSashOnly",  "bottomSash",  "tempered",
    "egress",          "fireDoor",    "uFactor",   "shgc",        "bayDepth",     "bowSections", "bayAngle",
    "bayCenter",       "baySides",    "bayLabel",  "nicheDepth",  "garageWindows"};
Json *resolve_opening(Json *p, Json *style, Json *o) {
    int type = family_type(style, is(o, "location", "exterior"));
    Json *base = get(style, "resolved"), *r = base ? copy(base) : node(OBJECT);
    Json *stored = stored_type(p, type);
    const char *family = text(style, "family");
    double width = num(o, "width"), height = num(o, "height");
    setstr(r, "family", family);
    setstr(r, "key", types[type].key);
    for (int i = 0; i < COUNT(dynamic_options); i++) {
        const char *key = dynamic_options[i];
        Json *src = get(o, key);
        if (!src)
            src = get(stored, key);
        if (!src)
            continue;
        if (src->kind == OBJECT)
            merge_fields(ensure(r, key, OBJECT), src);
        else
            put(r, key, copy(src));
    }
    if (get(r, "topEdge") && get(r, "topEdge")->kind == STRING)
        setbool(r, "topEdge",
                is(r, "topEdge", "show") || (is(r, "topEdge", "auto") && is(o, "kind", "opening")));
    bool pair = SAME(family, "double") ||
                (listed("hinged|pocket", family) && (is(r, "doorPanels", "double") || width >= 48));
    setbool(r, "pair", pair && !is(r, "doorPanels", "single"));
    if (SAME(family, "bifold"))
        setnum(r, "bifoldPanels",
               is(r, "doorPanels", "single")                                              ? 2
               : is(r, "doorPanels", "double") || num(style, "panels") == 4 || width > 36 ? 4
                                                                                          : 2);
    Json *arch = get(o, "arch");
    if (*text(arch, "type"))
        setstr(r, "arch", text(arch, "type"));
    double rise = number(arch, "rise",
                         number(style, "archRise",
                                is(r, "arch", "segment")  ? fmin(8, width / 4)
                                : is(r, "arch", "gothic") ? width * .75
                                : is(r, "arch", "tudor")  ? width / 4
                                                          : width / 3));
    if (is(r, "arch", "round"))
        rise = width / 2;
    if (is(r, "arch", "segment"))
        rise = fmin(rise, width / 2);
    if (is(r, "arch", "none") || !*text(r, "arch") ||
        !listed("hinged|double|entry|fixed-door|win-fixed|single-hung|double-hung|casement|awning|cased|"
                "wrapped|pass-through|niche",
                family))
        rise = 0;
    rise = fmin(rise, height - 1);
    if (rise <= .25) {
        setstr(r, "arch", "none");
        rise = 0;
    }
    setnum(r, "rise", rise);
    setnum(r, "spring", height - rise);
    return r;
}
/* Return only constants or pointers owned by the plan or library. */
const char *opening_material(Library lib, Json *p, Json *o, const char *slot) {
    if (slot[0] == 'c' && slot[1] >= '0' && slot[1] <= '9' && get(o, "mulled")) {
        char *end = NULL;
        long j = strtol(slot + 1, &end, 10);
        if (*end == ':' && j >= 0 && j < 200) {
            o = at(property(o, "mulled.components"), (int)j);
            slot = end + 1;
        }
    }
    Json *style = definition(lib, o);
    const char *base = text(get(style, "mats"), slot);
    if (!*base) {
        bool window =
            is(o, "kind", "window") && !is(style, "family", "pass-through") && !is(style, "family", "niche");
        if (SAME(slot, "leaf"))
            base = is(o, "kind", "door") ? "door-white" : "window-frame-white";
        else if (SAME(slot, "frame"))
            base = window ? "window-frame-white" : "trim-white";
        else if (SAME(slot, "casing") || SAME(slot, "skirt"))
            base = "trim-white";
        else if (SAME(slot, "lining"))
            base = "paint-white";
        else if (SAME(slot, "shutter"))
            base = "shutter-paint";
        else if (SAME(slot, "roof"))
            base = "roof-shingle-charcoal";
        else if (SAME(slot, "glass") || SAME(slot, "hardware")) {
            Json *defaults = stored_type(p, family_type(style, is(o, "location", "exterior")));
            const char *type = text(get(o, slot)          ? o
                                    : get(defaults, slot) ? defaults
                                                          : get(style, "resolved"),
                                    slot);
            if (SAME(slot, "glass")) {
                bool opaque = is(get(o, "opaqueGlass") ? o : defaults, "opaqueGlass", "opaque");
                base = opaque                  ? "glass-opaque"
                       : SAME(type, "frosted") ? "glass-frosted"
                       : SAME(type, "tinted")  ? "glass-tinted"
                                               : "glass-clear";
            } else {
                base = SAME(type, "black")        ? "metal-black"
                       : SAME(type, "brass")      ? "metal-brass"
                       : SAME(type, "chrome")     ? "metal-chrome"
                       : SAME(type, "bronze")     ? "metal-bronze"
                       : SAME(type, "stainless")  ? "metal-stainless"
                       : SAME(type, "galvanized") ? "metal-galvanized"
                                                  : "metal-brushed";
            }
        }
    }
    const char *old = *base ? surface_override(p, o, base) : "";
    return *old ? old : base;
}

Json *opening_details(Json *o) {
    return resolve_opening(plan(), definition(app.lib, o), o);
}

Json *opening_parts(Json *o) {
    Json *a = property(o, "mulled.components");
    if (!a || a->kind != ARRAY || count(a) < 2 || count(a) > 200)
        return NULL;
    Json *parts = node(ARRAY);
    EACH (a, i) {
        Json *c = at(a, i);
        if (!c || c->kind != OBJECT || num(c, "width") <= 0 || num(c, "height") <= 0) {
            drop(parts);
            return NULL;
        }
        Json *part = push(parts, copy(c));
        char key[1024];
        snprintf(key, sizeof key, "%s:c%d", id(o), i);
        setstr(part, "id", key);
        setstr(part, "wallId", text(o, "wallId"));
        setnum(part, "offset", num(o, "offset") - .5 * num(o, "width") + num(c, "x") + .5 * num(c, "width"));
        unset(part, "x");
        unset(part, "mulled");
        if (get(o, "showOpen2d"))
            setbool(part, "showOpen2d", flag(o, "showOpen2d"));
        if (get(o, "showOpen3d"))
            setbool(part, "showOpen3d", flag(o, "showOpen3d"));
        if (i)
            setbool(part, "mullL", true);
        if (i + 1 < count(a))
            setbool(part, "mullR", true);
    }
    return parts;
}
static Json *mull_draft(bool apply) {
    int n = selection_count();
    if (n < 2 || n > 200)
        return NULL;
    Json *ops = get(plan(), "openings"), *w = host(plan(), app.sel), *list[200];
    if (!w)
        return NULL;
    for (int i = 0; i < n; i++) {
        Json *o = list[i] = selected_at(i);
        if (!is(o, "wallId", id(w)) || get(o, "mulled") || is(o, "kind", "opening") ||
            find_id(ops, id(o)) != o || item_locked(o) || strlen(id(o)) > 900)
            return NULL;
    }
    qsort(list, (size_t)n, sizeof(Json *), compare_openings);
    for (int i = 1; i < n; i++) {
        double gap = num(list[i], "offset") - num(list[i - 1], "offset") -
                     .5 * (num(list[i], "width") + num(list[i - 1], "width"));
        if (gap > 24.000001 || gap < -.001)
            return NULL;
    }
    Json *first = list[0], *last = list[n - 1];
    double start = num(first, "offset") - num(first, "width") * .5,
           end = num(last, "offset") + num(last, "width") * .5;
    double center = (start + end) * .5, lo, hi;
    opening_span(plan(), w, center, &lo, &hi);
    if (num(first, "offset") < lo || num(last, "offset") > hi)
        return NULL;
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!selected(o) && is(o, "wallId", id(w)) && num(o, "offset") > start && num(o, "offset") < end)
            return NULL;
    }
    Json *unit0 = node(OBJECT),
         *components = put(put(unit0, "mulled", node(OBJECT)), "components", node(ARRAY));
    setstr(unit0, "id", id(first));
    setstr(unit0, "wallId", id(w));
    setstr(unit0, "style", text(first, "style"));
    setnum(unit0, "offset", center);
    for (int i = 0; i < n; i++) {
        Json *part = push(components, copy(list[i]));
        const char *skip[] = {"id", "wallId", "offset", "mulled", "mullL", "mullR"};
        for (int k = 0; k < COUNT(skip); k++)
            unset(part, skip[k]);
        if (!*text(part, "style"))
            setstr(part, "style", is(part, "kind", "door") ? "hinged" : "double-hung");
    }
    layout_unit(unit0);
    if (num(unit0, "width") > hi - lo + .01) {
        drop(unit0);
        return NULL;
    }
    center = clamp(center, lo + num(unit0, "width") * .5, hi - num(unit0, "width") * .5);
    setnum(unit0, "offset", center);
    if (!apply)
        return unit0;
    Json *mats = get(plan(), "materials");
    for (int i = 0; i < n; i++) {
        char key[1024];
        snprintf(key, sizeof key, "%s:c%d", id(first), i);
        move_finish(mats, id(list[i]), key);
    }
    select_one(NULL);
    for (int i = 1; i < n; i++)
        erase(plan(), list[i]);
    EACH (ops, i)
        if (at(ops, i) == first) {
            ops->child[i] = unit0;
            drop(first);
            break;
        }
    select_one(unit0);
    return unit0;
}
bool can_mull(void) {
    Json *candidate = mull_draft(false);
    if (!candidate)
        return false;
    drop(candidate);
    return true;
}
Json *mull_selected(void) {
    return mull_draft(true);
}
bool explode_selected(void) {
    Json *o = app.sel, *ops = get(plan(), "openings");
    if (!o || find_id(ops, id(o)) != o || item_locked(o))
        return false;
    Json *parts = opening_parts(o);
    if (!parts)
        return false;
    const char *layer = object_layer(plan(), o, NULL);
    select_one(NULL);
    EACH (parts, i) {
        Json *part = at(parts, i);
        Json *fresh = create(plan(), "openings", NULL);
        if (!i)
            setstr(fresh, "id", id(o));
        move_finish(get(plan(), "materials"), id(part), id(fresh));
        unset(part, "id");
        unset(part, "mullL");
        unset(part, "mullR");
        merge_fields(fresh, part);
        if (i && layer)
            assign_layer(fresh, layer);
        toggle_selection(fresh);
    }
    EACH (ops, k)
        if (at(ops, k) == o) {
            remove_at(ops, k);
            break;
        }
    drop(parts);
    return true;
}
/* The higher ranked side is inside. Equal room kinds leave the wall
   direction in control of windows and the hinge side in control of doors. */
static int room_rank(Library lib, Json *p, const Faces *faces, int index) {
    if (!faces || index < 0)
        return 0;
    const char *kind = room_kind(lib, p, faces->room[index].tag);
    return listed("interior|attic|open-below", kind) ? 2 : 1;
}
int opening_side(Library lib, Json *p, const Faces *faces, Json *w, Json *o, int sides[2], bool *exterior) {
    V mid = along(w, num(o, "offset")), d = mul(perp(unit(vec(w))), num(w, "thickness") * .5 + 4);
    int a = faces ? room_at(faces, add(mid, d)) : -1, b = faces ? room_at(faces, sub(mid, d)) : -1;
    if (sides) {
        sides[0] = a;
        sides[1] = b;
    }
    int left = room_rank(lib, p, faces, a), right = room_rank(lib, p, faces, b);
    if (exterior) {
        *exterior = left != right;
        if (!left && !right && (!faces || !faces->n))
            *exterior =
                is(w, "typeAuto", "exterior") || (!is(w, "typeAuto", "interior") && num(w, "thickness") > 5);
    }
    int side = left != right                                     ? (left < right ? 1 : -1)
               : is(o, "kind", "door") && !flag(o, "swingRight") ? -1
                                                                 : 1;
    return flag(o, "reverseSides") ? -side : side;
}
static int placement_type(int tool, int variant, Json *style, bool exterior) {
    if (style)
        return family_type(style, exterior);
    if (variant == SLIDING_DOOR)
        return exterior ? EXT_SLIDER : INT_SLIDER;
    if (variant == GARAGE_DOOR)
        return GARAGE_TYPE;
    if (variant == BAY_WINDOW)
        return BAY_TYPE;
    if (variant == BOW_WINDOW)
        return BOW_TYPE;
    return tool == DOOR ? (exterior ? EXT_DOOR : INT_DOOR) : tool == WINDOW_TOOL ? WIN_TYPE : DOORWAY_TYPE;
}
static Json *opening_draft(Json *w, double offset, int tool, int variant, Json *style, Json *options) {
    Json *o = node(OBJECT);
    setnum(o, "offset", offset);
    setstr(o, "wallId", id(w));
    bool exterior = false;
    if (w)
        opening_side(app.lib, plan(), &app.faces, w, o, NULL, &exterior);
    int type = placement_type(tool, variant, style, exterior);
    const OpeningType *t = types + type;
    Json *custom = stored_type(plan(), type), *styles = get(app.lib.data, "styles");
    Json *preset = find_id(styles, text(custom, "style"));
    if (!preset || !listed(t->families, text(preset, "family")))
        preset = find_id(styles, t->style);
    if (!style || (!get(options, "library") && listed("door-pocket|door-bifold-2|door-fixed|door-barn|door-"
                                                      "shower|window-box|opening-pass-through|window-niche",
                                                      id(style))))
        style = preset;
    if (!style) {
        drop(o);
        return NULL;
    }
    Json *size = style == preset ? custom : get(style, "defaults");
    bool door = is(style, "kind", "door");
    setnum(o, "width", clamp(number(options, "width", number(size, "width", t->width)), .1, 10000));
    setnum(o, "height", clamp(number(options, "height", number(size, "height", t->height)), .1, 10000));
    setnum(o, "sill", door ? 0 : clamp(number(options, "sill", number(size, "sill", t->sill)), 0, 10000));
    setstr(o, "kind", text(style, "kind"));
    setstr(o, "style", id(style));
    if (door)
        setstr(o, "location", exterior ? "exterior" : "interior");
    return o;
}
static Json *insert_opening(Json *draft) {
    Json *o = create(plan(), "openings", NULL);
    merge_fields(o, draft);
    return o;
}
Json *add_opening(Json *w, double offset, int tool, int variant, Json *style) {
    Json *o = opening_draft(w, offset, tool, variant, style, NULL);
    Json *entry = place_opening(plan(), w, o, offset) ? insert_opening(o) : NULL;
    drop(o);
    return entry;
}
bool opening_tool(void) {
    return app.tool == DOOR || app.tool == WINDOW_TOOL || app.tool == OPENING;
}
Json *opening_preset(void) {
    return opening_tool() ? opening_draft(NULL, 0, app.tool, app.variant, app.style, app.tool_options) : NULL;
}
static void edit_opening_preset(bool reset) {
    if (!opening_tool())
        return;
    Json *prefs = app.tool_options;
    if (reset) {
        unset(prefs, "width");
        unset(prefs, "height");
        unset(prefs, "sill");
    } else {
        Json *draft = opening_preset();
        if (!draft)
            return;
        if (!prefs)
            prefs = node(OBJECT);
        Json *choices = node(ARRAY), *styles = get(app.lib.data, "styles");
        EACH (styles, i) {
            Json *item = at(styles, i);
            if (is(item, "kind", text(draft, "kind")))
                setstr(list_row(choices, text(item, "label"), ""), "id", id(item));
        }
        const Setting f[] = {{L"Size", "width", L"Width", POSITIVE, 36, 6, 10000},
                             {L"Size", "height", L"Height", POSITIVE, 80, 6, 10000},
                             {L"Size", "sill", L"Sill height", DISTANCE, 32, 0, 10000},
                             {L"Size", "style", L"Style", CHOICE, 0, 0, 0, NULL, choices}};
        Setting fields[4] = {f[0], f[1]};
        int n = 2;
        if (is(draft, "kind", "window"))
            fields[n++] = f[2];
        if (app.style)
            fields[n++] = f[3];
        Inspector ui = {L"New Opening Settings", prefs, fields, n, NULL, NULL, draft};
        if (inspect_settings(&ui) && get(prefs, "style")) {
            app.style = find_id(styles, text(prefs, "style"));
            unset(prefs, "style");
            setnum(prefs, "library", 1);
        }
        drop(choices);
        drop(draft);
        if (!app.tool_options) {
            if (count(prefs))
                app.tool_options = prefs;
            else
                drop(prefs);
        }
    }
    update_ui();
    redraw();
}
static Json *opening_host(V pos, double reach, bool unlocked) {
    Json *walls = get(plan(), "walls"), *hit = NULL;
    double best = INFINITY, best_line = INFINITY;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!here(w) || listed("divider|deck-railing|railing|slab-footing", text(w, "kind")) ||
            !object_visible(plan(), w, "walls", false))
            continue;
        V a = pt(w, "a");
        double distance = dist(pos, closest(pos, a, pt(w, "b")));
        if (distance > reach + num(w, "thickness") * .5 || (unlocked && item_locked(w)))
            continue;
        double line = fabs(cross(unit(vec(w)), sub(pos, a)));
        if (distance < best - 1e-6 || (fabs(best - distance) < 1e-6 && line < best_line - 1e-6)) {
            best = distance;
            best_line = line;
            hit = w;
        }
    }
    return hit;
}
/* A drag may cross a junction only after the pointer is clearly closer to
   the new stretch. Try the current stretch if the new one is full. */
bool move_opening(Json *o, V target, bool paste) {
    Json *p = plan(), *old = paste ? NULL : host(p, o);
    if (!paste && (!old || item_locked(o) || item_locked(old)))
        return false;
    Json *w = opening_host(target, paste ? 24 : 12, true);
    double first = 0, last = 0;
    if (old)
        wall_stretch(p, old, num(o, "offset"), &first, &last);
    if (w) {
        double lo, hi, s = dot(sub(target, pt(w, "a")), unit(vec(w)));
        wall_stretch(p, w, s, &lo, &hi);
        if ((w != old || lo != first) && hi - lo >= num(o, "width") + num(w, "thickness") + 2 - 1e-6) {
            double to = dist(target, closest(target, along(w, lo), along(w, hi)));
            if (paste || to + 2 < dist(target, closest(target, along(old, first), along(old, last)))) {
                double center = paste ? s : lo + floor(s - lo + .5);
                if (place_opening(p, w, o, clamp(center, lo + 1e-6, hi - 1e-6)))
                    return true;
            }
        }
    }
    if (!old)
        return false;
    double s = dot(sub(target, pt(old, "a")), unit(vec(old)));
    return place_opening(p, old, o, clamp(first + floor(s - first + .5), first + 1e-6, last - 1e-6));
}
static void drag_hinge(Json *o, Json *w, V dest) {
    V u = unit(vec(w)), dir = sub(dest, along(w, num(o, "offset")));
    if (fabs(dot(dir, u)) > fmin(3, num(o, "width") / 6))
        setbool(o, "hingeAtB", dot(dir, u) > 0);
    double depth = dot(dir, perp(u));
    if (is(o, "kind", "door") && fabs(depth) > num(w, "thickness") * .5)
        setbool(o, "swingRight", depth < 0);
}
OpeningPlacement opening_candidate(Json *host0, V pos, const V *toward) {
    Json *w = host0 ? host0 : opening_host(pos, 24 / fmax(.05, tool_zoom()) + 6, false);
    OpeningPlacement placement = {.wall = w};
    if (!w)
        return placement;
    V dir = unit(vec(w)), hit = closest(pos, pt(w, "a"), pt(w, "b"));
    double offset = dot(sub(hit, pt(w, "a")), dir);
    bool right = dot(sub(pos, hit), perp(dir)) < 0;
    Json *draft = opening_draft(w, offset, app.tool, app.variant, app.style, app.tool_options);
    if (!draft)
        return placement;
    Json *ops = get(plan(), "openings");
    if (dist(hit, pos) <= num(w, "thickness") * .5 + 6 / fmax(.05, tool_zoom()))
        EACH (ops, i) {
            Json *o = at(ops, i);
            if (!is(o, "wallId", id(w)) || fabs(offset - num(o, "offset")) > num(o, "width") * .5)
                continue;
            placement.existing = o;
            if (!app.style || is(draft, "kind", "window") || is(o, "kind", "window") || get(o, "mulled") ||
                item_locked(o) || item_locked(w)) {
                drop(draft);
                placement.fit = true;
                return placement;
            }
            Json *fill = copy(o);
            setstr(fill, "style", text(draft, "style"));
            setstr(fill, "kind", text(draft, "kind"));
            if (is(draft, "kind", "door")) {
                setstr(fill, "location", text(draft, "location"));
                setnum(fill, "sill", 0);
                if (!is(o, "kind", "door"))
                    setbool(fill, "swingRight", right);
            }
            drop(draft);
            draft = fill;
            placement.fit = true;
            break;
        }
    if (!placement.existing) {
        double lo, hi;
        wall_stretch(plan(), w, offset, &lo, &hi);
        double center = host0 ? offset : clamp(lo + floor(offset - lo + .5), lo + 1e-6, hi - 1e-6);
        double top = wall_top(w, lo) - num(draft, "sill") - 2;
        setnum(draft, "height", fmax(6, fmin(num(draft, "height"), top)));
        if (is(draft, "kind", "door") && right)
            setbool(draft, "swingRight", true);
        placement.fit = !item_locked(w) && hi - lo >= num(draft, "width") + num(w, "thickness") + 2 - 1e-6 &&
                        place_opening(plan(), w, draft, center);
    }
    if (toward && dist(pos, *toward) * tool_zoom() > 4)
        drag_hinge(draft, w, *toward);
    placement.draft = draft;
    return placement;
}
bool place_candidate(OpeningPlacement c) {
    if (!c.fit) {
        drop(c.draft);
        return false;
    }
    Json *o = c.existing;
    if (!c.draft) {
        select_one(o);
        update_ui();
        redraw();
        return true;
    }
    if (o)
        merge_fields(o, c.draft);
    else
        o = insert_opening(c.draft);
    drop(c.draft);
    select_one(o);
    changed(true);
    return true;
}
static bool swinging_door(Json *o) {
    return is(o, "kind", "door") && !get(o, "mulled") &&
           listed("hinged|double|entry|shower", text(definition(app.lib, o), "family"));
}
bool swing_grip(Json *o, Json *w, V *pos) {
    if (!swinging_door(o))
        return false;
    Json *r = opening_details(o);
    bool pair = flag(r, "pair"), b = !pair && flag(o, "hingeAtB");
    double width = fmax(0, num(o, "width") - 1.5), arm = width * .82 / (pair ? 2 : 1);
    double th = clamp(flag(r, "showOpen2d") ? num(r, "openAngle") : 0, 14, 166) * PI / 180;
    V u = unit(vec(w)), hinge = along(w, num(o, "offset") + (b ? .5 : -.5) * width);
    *pos = add(add(hinge, mul(u, (b ? -1 : 1) * arm * cos(th))),
               mul(perp(u), (flag(o, "swingRight") ? -1 : 1) * (num(w, "thickness") * .5 + arm * sin(th))));
    drop(r);
    return width > 0;
}
bool swing_drag(Json *o, Json *w, V pos) {
    if (!swinging_door(o) || num(o, "width") <= 1.5)
        return false;
    Json *r = opening_details(o);
    bool pair = flag(r, "pair"), b = flag(o, "hingeAtB");
    V u = unit(vec(w)), dir = sub(pos, along(w, num(o, "offset")));
    double x = dot(dir, u), y = dot(dir, perp(u));
    double half = (num(o, "width") - 1.5) * .5, reach = pair ? half : 2 * half;
    if (pair)
        b = x > 0;
    else {
        double score0 = fabs(hypot(x + half, y) - reach) - (b ? 0 : .2 * reach),
               score1 = fabs(hypot(x - half, y) - reach) - (b ? .2 * reach : 0);
        b = score1 < score0;
        setbool(o, "hingeAtB", b);
    }
    double angle = atan2(fabs(y), half + (b ? -x : x)) * 180 / PI;
    angle = angle < 6 ? 0 : fabs(angle - 90) < 4 ? 90 : round(angle);
    setnum(o, "openAngle", clamp(angle, 0, pair ? 90 : 180));
    setbool(o, "swingRight", y < 0);
    if (angle > 0 && !flag(r, "showOpen2d"))
        setbool(o, "showOpen2d", true);
    drop(r);
    return true;
}
/* The same stations are used for the glass, corner posts, roof and schedule. */
int bay_profile(Json *o, Json *r, V points[13]) {
    double w = num(o, "width"), d = clamp(number(r, "bayDepth", 16), 4, 48);
    bool bow = is(r, "family", "bow");
    if (!bow && !listed("bay|box|garden", text(r, "family")))
        return 0;
    int n = bow ? (int)clamp(round(number(r, "bowSections", 5)), 2, 12) : 3;
    if (bow && w <= 4) {
        for (int i = 0; i <= n; i++)
            points[i] = v(w * (i / (double)n - .5), 0);
    } else if (bow) {
        double rise = clamp(d, .25, w * .5 - 1), rad = w * w / (8 * rise) + rise * .5;
        double start = atan2(rad - rise, -w * .5), end = PI - start;
        for (int i = 0; i <= n; i++) {
            double a = start + (end - start) * i / n;
            points[i] = v(rad * cos(a), rise - rad + rad * sin(a));
        }
    } else {
        double angle = (is(r, "family", "garden") ? 90 : clamp(num(r, "bayAngle"), 15, 90)) * PI / 180;
        double run = angle >= PI * .5 - 1e-6 ? 0 : d / tan(angle), limit = fmax(0, (w - 12) * .5);
        if (run > limit) {
            run = limit;
            d = run * tan(angle);
        }
        points[1] = v(run - w * .5, d);
        points[2] = v(w * .5 - run, d);
    }
    points[0] = v(-w * .5, 0);
    points[n] = v(w * .5, 0);
    return n;
}
const char *bay_style(Json *r, int i, int n) {
    const char *type = is(r, "family", "garden")
                           ? "fixed"
                           : text(r, n >= 3 && (i == 0 || i == n - 1) ? "baySides" : "bayCenter");
    return SAME(type, "casement")      ? "window-casement"
           : SAME(type, "double-hung") ? "double-hung"
           : SAME(type, "single-hung") ? "window-single-hung"
           : SAME(type, "awning")      ? "window-awning"
                                       : "window-fixed";
}

double room_beside(Json *p, Json *w, Json *o, int side) {
    double lo, hi, center = num(o, "offset"), edge = center + side * num(o, "width") * .5;
    wall_stretch(p, w, center, &lo, &hi);
    double room = (side < 0 ? edge - lo : hi - edge) - num(w, "thickness") * .5;
    Json *ops = get(p, "openings");
    EACH (ops, i) {
        Json *x = at(ops, i);
        if (!is(x, "wallId", id(w)) || is(x, "id", id(o)))
            continue;
        double delta = side * (num(x, "offset") - edge) - num(x, "width") * .5;
        if (delta >= -.01)
            room = fmin(room, delta);
    }
    return fmax(room, 0);
}
/* All distances are measured from the same wall centerline for both views. */
int opening_panels(Json *p, Json *def, Json *w, Json *o, Json *r, int exterior, bool three, Leaf leaves[8]) {
    const char *family = text(def, "family");
    bool door = is(o, "kind", "door"), casement = SAME(family, "casement"), slider = SAME(family, "sliding"),
         win_slide = SAME(family, "win-sliding"), bypass = SAME(family, "bypass"), barn = SAME(family, "barn"),
         pocket = SAME(family, "pocket"), fold = SAME(family, "bifold"), garage = SAME(family, "garage"),
         shower = SAME(family, "shower"), entry = SAME(family, "entry"), fixed = SAME(family, "fixed-door"),
         swing = listed("hinged|double|entry|shower", family), sash = listed("single-hung|double-hung", family);
    if (!swing && !fold && !garage && !pocket && !slider && !bypass && !win_slide && !sash && !barn &&
        !casement && !fixed && !listed("awning|hopper", family))
        return 0;
    bool open = flag(r, three ? "showOpen3d" : "showOpen2d"), pair = flag(r, "pair"),
         at_b = flag(o, "hingeAtB");
    double width = num(o, "width"), height = num(o, "height"), center = num(o, "offset"),
           half = num(w, "thickness") * .5;
    double jamb = clamp(door ? (slider   ? 1.5
                                : shower ? 1
                                         : .75)
                             : number(r, "frameWidth", 1.5),
                        .01, fmin(width, height) * .24);
    double side = flag(o, "swingRight") ? -1 : 1;
    double pct = open ? clamp(num(r, "openPct") * .01, 0, 1) : 0;
    double angle = open ? clamp(num(r, "openAngle"), 0, casement || pair ? 90 : 180) * PI / 180 : 0;
    double clear = width - 2 * jamb, first = center - clear * .5;
    V u = unit(vec(w)), normal = perp(u);
    int cells = (int)clamp(number(def, "panels", 1), 1, 3);
    if (sash)
        cells = width > 96 ? 3 : width > 54 ? 2 : 1;
    int n = fold ? (int)clamp(num(r, "bifoldPanels"), 2, 4) : sash ? 2 * cells : pair ? 2 : cells;
    if (clear <= 0 || height <= 0)
        return 0;
    double entry_width = clear >= 52 ? fmin(36, clear - 25) : clear;
    double high = height - jamb;
    if (entry && height >= 92)
        high = fmin(80, high - 10);
    if ((sash || casement || SAME(family, "awning") || entry) && num(r, "rise") > 0)
        high = fmin(high, fmax(jamb, num(r, "spring") - 1));
    for (int i = 0; i < n; i++) {
        Leaf leaf = {.low = door ? num(r, "undercut") : jamb,
                     .high = high,
                     .glass = !door || slider || shower || is(def, "design", "full-lite") ||
                              is(def, "design", "glass-slab")};
        double span = clear / n, x = first + span * i, z = 0;
        bool right = n == 1 ? at_b : i * 2 >= n;
        if (fold) {
            right = n == 4 ? i >= 2 : at_b;
            double sign = right ? -1 : 1, seg = fmax(.01, span - .1);
            double alpha = !three && open && angle < PI / 18 ? PI / 6 : fmin(85 * PI / 180, angle);
            double along0 = sign * seg * cos(alpha), out = side * seg * sin(alpha);
            x = (right ? first + clear : first) + (i % 2) * along0;
            z = side * (half - 1.25) + (i % 2) * out;
            leaf.a = add(along(w, x), mul(normal, z));
            leaf.b = add(add(leaf.a, mul(u, along0)), mul(normal, i % 2 ? -out : out));
            leaf.closed = leaf.b;
            leaf.high = fmax(0, high - 1.25);
            leaves[i] = leaf;
            continue;
        }
        if (casement || sash) {
            int cell = sash ? i / 2 : i;
            double mull = fmin(sash ? 2 : 1.75, clear * .15);
            span = (clear - mull * (cells - 1)) / cells;
            x = first + cell * (span + mull);
            z = exterior * clamp(half - 2.5, 0, half);
        }
        if (swing || casement) {
            if (entry) {
                span = entry_width;
                x = center - span * .5;
            }
            if (pair && flag(r, "swingFromCenter"))
                right = !right;
            z = casement ? z + exterior * .9 : side * (shower ? .19 : fmax(0, half - (entry ? .5 : 0)));
            double sign = casement ? exterior : side;
            double a = angle;
            if (pair && !is(r, "pairSwing", "both") && *text(r, "pairSwing")) {
                bool left = (i == 1) == (side > 0);
                if (left != is(r, "pairSwing", "left"))
                    a = 0;
            }
            if (casement && cells == 3 && i == 1)
                a = 0;
            leaf.sweep = sign * (right ? -1 : 1) * a;
            leaf.a = add(along(w, x + (right ? span : 0)), mul(normal, z));
            leaf.closed = add(along(w, x + (right ? 0 : span)), mul(normal, z));
            leaf.b = add(leaf.a, rotate(sub(leaf.closed, leaf.a), leaf.sweep));
            leaves[i] = leaf;
            continue;
        }
        if (pocket) {
            int sign = right ? 1 : -1;
            x += sign * fmin(span * pct, fmax(0, room_beside(p, w, o, sign) - 1));
        } else if (slider || win_slide || bypass) {
            double overlap = fmin(slider ? 1.75 : 1.5, span * .45);
            span = (clear + overlap * (n - 1)) / n;
            x = first + i * (span - overlap);
            int active = slider ? (n == 3 || at_b ? 1 : 0) : 0;
            bool moving = win_slide ? i != 1 : i == active;
            if (win_slide && n == 3) {
                double edge = clear * .25 + overlap * .5;
                x = first + (i == 0 ? 0 : i == 1 ? edge - overlap : clear - edge);
                span = i == 1 ? clear * .5 + overlap : edge;
            }
            if (moving)
                x += (i ? -1 : 1) * pct * (span - overlap);
            z = (moving ? -1 : 1) * exterior * (slider ? 1 : .85);
        } else if (barn) {
            double lo, hi;
            wall_stretch(p, w, center, &lo, &hi);
            span = width + 4;
            x = center - span * .5 + (at_b ? 1 : -1) * pct * span;
            z = side * (half + 3.6 - num(r, "thickness") * .5);
            leaf.low = .75;
            leaf.high = fmax(24, fmin(height + 2, wall_top(w, lo) - num(o, "sill") - 9));
        } else if (sash) {
            double mid = jamb + (high - jamb) * clamp(num(r, "bottomSash"), 20, 80) * .01;
            double lift = pct * fmax(0, fmin(high - mid, mid - jamb - 2 * num(r, "sashWidth")));
            leaf.low = (i % 2) ? mid - .6 : jamb + lift;
            leaf.high = (i % 2) ? high : fmin(high, mid + .6 + lift);
            z += exterior * (i % 2 ? .85 : -.85);
        } else if (garage) {
            leaf.low = high * pct;
            z = -exterior * (half + 1);
        }
        leaf.a = add(along(w, x), mul(normal, z));
        leaf.b = leaf.closed = add(leaf.a, mul(u, span));
        leaves[i] = leaf;
    }
    return n;
}
int opening_leaves(Json *def, Json *w, Json *o, bool three, Leaf leaves[8]) {
    Json *r = resolve_opening(plan(), def, o);
    int side = opening_side(app.lib, plan(), &app.faces, w, o, NULL, NULL);
    int n = opening_panels(plan(), def, w, o, r, side, three, leaves);
    drop(r);
    return n;
}
bool operable(Json *o, bool three) {
    if (get(o, "mulled")) {
        Json *parts = property(o, "mulled.components");
        EACH (parts, j)
            if (operable(at(parts, j), three))
                return true;
        return false;
    }
    Json *spec = definition(app.lib, o);
    const char *f = text(spec, "family");
    if (is(o, "kind", "door"))
        return !SAME(f, "fixed-door");
    if (SAME(f, "bay") || SAME(f, "box") || SAME(f, "bow")) {
        Json *def = opening_details(o);
        const char *units[] = {"bayCenter", "baySides"};
        int limit = SAME(f, "bow") && number(o, "bowSections", number(def, "bowSections", 5)) < 3 ? 1 : 2;
        for (int i = 0; i < limit; i++) {
            const char *k = units[i], *unit0 = text(get(o, k) ? o : def, k);
            if (three ? (*unit0 && !SAME(unit0, "fixed")) : SAME(unit0, "casement")) {
                drop(def);
                return true;
            }
        }
        drop(def);
        return false;
    }
    return SAME(f, "casement") || SAME(f, "awning") || SAME(f, "hopper") || SAME(f, "win-sliding") ||
           (three && (SAME(f, "single-hung") || SAME(f, "double-hung")));
}
void flip_opening(Json *o, const char *key, bool doors_only) {
    setbool(o, key, !flag(o, key));
    Json *parts = property(o, "mulled.components");
    EACH (parts, i) {
        Json *part = at(parts, i);
        if (!doors_only || is(part, "kind", "door"))
            setbool(part, key, !flag(part, key));
    }
}
static void open_leaf(Json *o) {
    Json *r = opening_details(o);
    const char *f = text(r, "family");
    bool swings = listed("hinged|double|entry|shower|bifold|casement|awning|hopper", f);
    bool bay = listed("bay|box|bow", f);
    if ((swings || bay) && !num(r, "openAngle"))
        setnum(o, "openAngle", listed("bifold|awning|hopper", f) || bay ? 30 : 90);
    if (!swings && !num(r, "openPct"))
        setnum(o, "openPct", 50);
    drop(r);
}
bool opening_command(int cmd) {
    if (cmd == NEW_OPENING_OPTIONS || cmd == RESET_OPENING_OPTIONS) {
        edit_opening_preset(cmd == RESET_OPENING_OPTIONS);
        return true;
    }
    if (cmd >= SLIDING_DOOR && cmd <= BOW_WINDOW) {
        start_variant(cmd == SLIDING_DOOR || cmd == GARAGE_DOOR ? DOOR : WINDOW_TOOL, cmd, NULL);
        return true;
    }
    if (cmd == MAKE_UNIT) {
        if (mull_selected())
            changed(true);
        else
            notice(L"Select adjacent windows or doors on one wall. Use gaps up to 24 inches and keep them on "
                   L"the same side of a wall junction.");
        return true;
    }
    if (cmd == EXPLODE_UNIT) {
        if (explode_selected())
            changed(true);
        else
            notice(L"Select a mulled window or door unit first.");
        return true;
    }
    if (cmd >= OPEN_2D && cmd <= CLOSE_3D) {
        const char *key = cmd <= CLOSE_2D ? "showOpen2d" : "showOpen3d";
        bool open = cmd == OPEN_2D || cmd == OPEN_3D, edited = false;
        for (int i = 0; i < selection_count(); i++) {
            Json *o = selected_at(i);
            if (!get(o, "wallId") || get(o, "s0") || item_locked(o) || !operable(o, cmd >= OPEN_3D))
                continue;
            setbool(o, key, open);
            edited = true;
            if (open) {
                Json *parts = property(o, "mulled.components");
                if (!count(parts))
                    open_leaf(o);
                EACH (parts, j)
                    if (operable(at(parts, j), cmd >= OPEN_3D))
                        open_leaf(at(parts, j));
            }
        }
        if (edited)
            changed(true);
        return true;
    }
    if (cmd == OPENING_DEFAULTS) {
        opening_specification(NULL);
        return true;
    }
    return false;
}

static int opening_default(void) {
    Json *rows = node(ARRAY);
    for (int i = 0; i < COUNT(types); i++)
        list_row(rows, types[i].label, "Choose a style, size and shared options for this type.");
    int n = choose_item(NULL, L"Door and Window Defaults", rows, 0, L"Edit");
    drop(rows);
    return n;
}
static bool configure_opening(Json *o, Json *w, int type) {
    bool defaults = type >= 0;
    Json *styles = get(app.lib.data, "styles"), *def = definition(app.lib, o);
    bool door = is(o, "kind", "door"), window = is(o, "kind", "window");
    bool floor_opening = door || (!window && num(o, "sill") < 1);
    Json *items = node(ARRAY);
    EACH (styles, i) {
        Json *item = at(styles, i);
        if (is(item, "kind", text(o, "kind")) &&
            (!defaults || listed(types[type].families, text(item, "family"))))
            setstr(list_row(items, text(item, "label"), ""), "id", id(item));
    }
    Setting f[] = {
        {L"General", "style", L"Style", CHOICE, 0, 0, 0, NULL, items},
        {L"General", "width", L"Width", POSITIVE, 36, .1, 10000},
        {L"General", "height", L"Height", POSITIVE, 80, .1, 10000},
        {L"General", "sill", L"Height above floor", DISTANCE, 0, 0, 10000},
        {L"General", "hingeAtB", L"Hinge on opposite jamb", CHECK_BOX},
        {L"General", "swingRight", L"Reverse swing", CHECK_BOX},
        {L"General", "reverseSides", L"Reverse inside and outside", CHECK_BOX},
        {L"General", "labelText", L"Plan label", LABEL},
        {L"Operation", "showOpen2d", L"Open in plan", CHECK_BOX, door || is(def, "family", "casement")},
        {L"Operation", "showOpen3d", L"Open in 3D", CHECK_BOX, door},
        {L"Operation", "openAngle", L"Swing angle (degrees)", REAL_VALUE, number(def, "openAngle", 90), 0, 180},
        {L"Operation", "openPct", L"Slide open (%)", REAL_VALUE, number(def, "openPct", 50), 0, 100},
        {L"Operation", "doorPanels", L"Door panels", CHOICE, 0, 0, 0,
         "auto=Automatic|single=Single|double=Double"},
        {L"Operation", "pairSwing", L"Swing leaves", CHOICE, 0, 0, 0, "both=Both|left=Left|right=Right"},
        {L"Operation", "swingFromCenter", L"Hinge at center", CHECK_BOX},
        {L"Operation", "thickness", L"Panel thickness", POSITIVE, 1.75, .25, 4},
        {L"Operation", "undercut", L"Bottom gap", DISTANCE, .5, 0, 12},
        {L"Operation", "swingBoth", L"Swing both ways", CHECK_BOX},
        {L"Operation", "topEdge", L"Top edge in plan", CHOICE, 0, 0, 0, "auto=Automatic|show=Show|hide=Hide"},
        {L"Operation", "bottomSash", L"Bottom sash (%)", REAL_VALUE, 50, 20, 80},
        {L"Frame and trim", "frameWidth", L"Frame width", POSITIVE, 1.5, .5, 6},
        {L"Frame and trim", "sashWidth", L"Sash width", POSITIVE, 1.75, .5, 6},
        {L"Frame and trim", "casing.style", L"Casing", CHOICE, 0, 0, 0,
         "flat=Flat|none=None|colonial=Colonial|craftsman=Craftsman|brickmould=Brickmould"},
        {L"Frame and trim", "casing.width", L"Casing width", POSITIVE, 3.5, .5, 16},
        {L"Frame and trim", "casing.interior", L"Interior casing", CHECK_BOX, 1},
        {L"Frame and trim", "casing.exterior", L"Exterior casing", CHECK_BOX, 1},
        {L"Frame and trim", "casing.extStyle", L"Exterior profile", CHOICE, 0, 0, 0,
         "flat=Flat|none=None|colonial=Colonial|craftsman=Craftsman|brickmould=Brickmould"},
        {L"Frame and trim", "casing.extWidth", L"Exterior casing width", POSITIVE, 2, .5, 16},
        {L"Frame and trim", "sillTrim", L"Sill trim", CHOICE, 0, 0, 0,
         "auto=Automatic|none=None|stool-apron=Stool and apron|exterior=Exterior|both=Both"},
        {L"Frame and trim", "arch.type", L"Arch", CHOICE, 0, 0, 0,
         "none=None|round=Round|elliptical=Elliptical|gothic=Gothic|tudor=Tudor|segment=Segmental"},
        {L"Frame and trim", "arch.rise", L"Arch rise", POSITIVE, 12, .1, 1000},
        {L"Glass and hardware", "glass", L"Glass", CHOICE, 0, 0, 0,
         "clear=Clear|frosted=Frosted|tinted=Tinted"},
        {L"Glass and hardware", "opaqueGlass", L"Opaque glass", CHOICE, 0, 0, 0,
         "auto=Automatic|opaque=Always|transparent=Never"},
        {L"Glass and hardware", "lites", L"Grid pattern", CHOICE, 0, 0, 0,
         "none=None|colonial=Colonial|prairie=Prairie|craftsman=Craftsman|diamond=Diamond"},
        {L"Glass and hardware", "liteCols", L"Columns", INTEGER, 3, 1, 12},
        {L"Glass and hardware", "liteRows", L"Rows", INTEGER, 2, 1, 12},
        {L"Glass and hardware", "muntinWidth", L"Divider width", POSITIVE, .75, .25, 3},
        {L"Glass and hardware", "topSashOnly", L"Top sash only", CHECK_BOX},
        {L"Glass and hardware", "hardware", L"Hardware finish", CHOICE, 0, 0, 0,
         "nickel=Nickel|chrome=Chrome|black=Black|bronze=Bronze|brass=Brass|stainless=Stainless|galvanized="
         "Galvanized"},
        {L"Treatments", "shutters.style", L"Shutters", CHOICE, 0, 0, 0,
         "none=None|louvered=Louvered|panel=Panel|board=Board"},
        {L"Treatments", "shutters.width", L"Shutter width (0 = auto)", DISTANCE, 0, 0, 120},
        {L"Treatments", "treatment.kind", L"Window treatment", CHOICE, 0, 0, 0,
         "none=None|curtains=Curtains|curtains-valance=Curtains with "
         "valance|blinds=Blinds|shade=Shade|valance=Valance"},
        {L"Treatments", "treatment.color", L"Color (#RRGGBB)", HEX_COLOR, 0, 0, 0, "#DDD9CD"},
        {L"Treatments", "lintel.interior", L"Interior lintel", CHECK_BOX},
        {L"Treatments", "lintel.exterior", L"Exterior lintel", CHECK_BOX},
        {L"Treatments", "lintel.width", L"Lintel height", POSITIVE, 4, .01, 100},
        {L"Treatments", "lintel.extend", L"Lintel extension", DISTANCE, 0, 0, 100},
        {L"Curtains and blinds", "treatments.curtains", L"Curtains", CHOICE, 0, 0, 0,
         "none=None|panels=Drapery panels (open)|panels-closed=Drapery panels (closed)|valance=Drapes with "
         "valance|sheers=Sheers with drapes|cafe=Cafe curtains"},
        {L"Curtains and blinds", "treatments.floor", L"Height off floor", DISTANCE, .5, 0, 120},
        {L"Curtains and blinds", "treatments.above", L"Height above casing", DISTANCE, 4, 0, 48},
        {L"Curtains and blinds", "treatments.blinds", L"Blinds", CHOICE, 0, 0, 0,
         "none=None|mini-blinds=Mini blinds|blinds=Faux wood blinds|vertical=Vertical blinds|roller=Roller "
         "shade|roman=Roman shade|cellular=Cellular shade"},
        {L"Curtains and blinds", "treatments.lowered", L"Lowered or closed (%)", REAL_VALUE, blind_default(o),
         0, 100},
        {L"Rough opening", "roSide", L"Clearance per jamb", DISTANCE, floor_opening ? 1 : .5, 0, 12},
        {L"Rough opening", "roTop", L"Clearance above", DISTANCE, number(o, "roSide", floor_opening ? 1 : .5),
         0, 12},
        {L"Rough opening", "roBottom", L"Clearance below", DISTANCE, floor_opening ? 0 : .5, 0, 12},
        {L"Rough opening", "headerSize", L"Header lumber", CHOICE, 0, 0, 0, "=Automatic|2x4|2x6|2x8|2x10|2x12"},
        {L"Rough opening", "trimmers", L"Trimmers per side", INTEGER, num(o, "width") > 72 ? 2 : 1, 0, 4},
        {L"Rough opening", "kings", L"King studs per side", INTEGER, 1, 0, 4},
        {L"Schedule", "tempered", L"Tempered glass", CHECK_BOX},
        {L"Schedule", "fireDoor", L"Fire door", CHECK_BOX},
        {L"Schedule", "egress", L"Egress window", CHECK_BOX},
        {L"Schedule", "uFactor", L"U-factor", REAL_VALUE, .3, 0, 2},
        {L"Schedule", "shgc", L"Solar heat gain coefficient", REAL_VALUE, .4, 0, 1},
        {L"Specialty", "bayDepth", L"Bay depth", POSITIVE, 18, 4, 48},
        {L"Specialty", "bayAngle", L"Bay angle (degrees)", REAL_VALUE, 45, 15, 90},
        {L"Specialty", "bowSections", L"Bow sections", INTEGER, 5, 2, 12},
        {L"Specialty", "bayLabel", L"Bay and bow labels", CHOICE, 0, 0, 0,
         "single=Whole unit|components=Each window|none=No labels"},
        {L"Specialty", "bayCenter", L"Center windows", CHOICE, 0, 0, 0,
         "fixed=Fixed|double-hung=Double hung|single-hung=Single hung|casement=Casement|awning=Awning"},
        {L"Specialty", "baySides", L"Side windows", CHOICE, 0, 0, 0,
         "double-hung=Double hung|fixed=Fixed|single-hung=Single hung|casement=Casement|awning=Awning"},
        {L"Specialty", "nicheDepth", L"Niche depth", POSITIVE, 3, 1, 24},
        {L"Specialty", "garageWindows", L"Garage windows", CHECK_BOX},
        {L"Placement", "offset", L"Center from wall start", DISTANCE, 0, 0, length(vec(w))}};
    Json *resolved = opening_details(o);
    const char *kind = text(resolved, "arch");
    Json *arch = node(OBJECT);
    setstr(arch, "type", kind);
    setnum(arch, "rise", num(resolved, "rise") > 0 ? num(resolved, "rise") : 12);
    put(resolved, "arch", arch);
    setstr(resolved, "style", id(def));
    setstr(resolved, "topEdge", "auto");
    if (!num(resolved, "liteRows"))
        unset(resolved, "liteRows");
    if (!num(resolved, "liteCols"))
        unset(resolved, "liteCols");
    int fields = 0;
    for (int j = 0; j < COUNT(f); j++) {
        const char *key = f[j].path;
        if (type != -1 && SAME(key, "offset"))
            continue;
        if (floor_opening && SAME(key, "roBottom"))
            continue;
        if (defaults) {
            bool allowed = listed("style|width|height|sill", key);
            for (int k = 0; k < COUNT(dynamic_options); k++) {
                size_t len = strlen(dynamic_options[k]);
                if (!strncmp(key, dynamic_options[k], len) && (key[len] == '.' || !key[len]))
                    allowed = true;
            }
            if (!allowed || (door && SAME(key, "sill")))
                continue;
        }
        if (!strncmp(f[j].path, "treatments.", 11) && !accepts_treatment(o))
            continue;
        if (!strncmp(f[j].path, "treatment.", 10) && !defaults && accepts_treatment(o) &&
            !get(o, "treatment") && is(get(resolved, "treatment"), "kind", "none"))
            continue;
        f[fields++] = f[j];
    }
    wchar_t caption[128];
    if (defaults) {
        char title[128];
        snprintf(title, sizeof title, "%s Defaults", types[type].label);
        wide(caption, COUNT(caption), title);
    }
    Inspector ui = {defaults ? caption
                    : door   ? L"Door Specification"
                    : window ? L"Window Specification"
                             : L"Opening Specification",
                    o,
                    f,
                    fields,
                    NULL,
                    NULL,
                    resolved};
    bool accepted = inspect_settings(&ui);
    drop(items);
    if (accepted) {
        const char *groups[] = {"casing", "shutters", "lintel", "treatment", "arch"};
        for (int j = 0; j < COUNT(groups); j++) {
            const char *key = groups[j];
            Json *edited = get(o, key), *initial = get(resolved, key);
            if (edited && initial && edited->kind == OBJECT && initial->kind == OBJECT) {
                EACH (initial, i) {
                    Json *field0 = at(initial, i);
                    if (!get(edited, field0->key))
                        put(edited, field0->key, copy(field0));
                }
            }
        }
    }
    drop(resolved);
    return accepted;
}
static void edit_opening_type(int i);
void opening_defaults_for(int cmd) {
    int i;
    if (!cmd)
        i = opening_default();
    else {
        Json *style = cmd >= STYLES && cmd < UNITS_MENU ? at(get(app.lib.data, "styles"), cmd - STYLES) : NULL;
        i = placement_type(cmd, cmd, style, false);
        int other = placement_type(cmd, cmd, style, true);
        if (other != i) {
            Json *rows = node(ARRAY);
            list_row(rows, types[i].label, "For doors in interior walls.");
            list_row(rows, types[other].label, "For doors in exterior walls.");
            int which = choose_item(NULL, L"Door Defaults", rows, 0, L"Edit");
            drop(rows);
            if (which < 0)
                return;
            i = which ? other : i;
        }
    }
    edit_opening_type(i);
}
void opening_defaults_named(const char *key) {
    for (int i = 0; i < COUNT(types); i++)
        if (SAME(key, types[i].key)) {
            edit_opening_type(i);
            return;
        }
}
static void edit_opening_type(int i) {
    if (i < 0 || i >= COUNT(types))
        return;
    Json *s = settings(plan()), *def = find_id(get(app.lib.data, "styles"), types[i].style);
    Json *temp = node(OBJECT);
    setnum(temp, "width", types[i].width);
    setnum(temp, "height", types[i].height);
    setnum(temp, "sill", types[i].sill);
    setstr(temp, "style", id(def));
    merge_fields(temp, stored_type(plan(), i));
    setstr(temp, "kind", text(def, "kind"));
    if (i == EXT_DOOR || i == EXT_SLIDER)
        setstr(temp, "location", "exterior");
    if (configure_opening(temp, NULL, i)) {
        unset(temp, "kind");
        unset(temp, "location");
        put(ensure(s, "openingDefaults", OBJECT), types[i].key, temp);
        changed(true);
    } else
        drop(temp);
}
bool opening_specification(Json *o) {
    if (o && find_id(get(plan(), "openings"), id(o)) != o)
        return false;
    if (!o) {
        opening_defaults_for(0);
        return true;
    }
    Json *w = host(plan(), o), *draft = copy(o);
    if (!w) {
        drop(draft);
        return true;
    }
    bool apply = false;
    Json *parts = property(draft, "mulled.components");
    if (count(parts) > 1) {
        Json *rows = node(ARRAY), *styles = get(app.lib.data, "styles");
        list_row(rows, "Unit position", "Move the entire unit along its wall.");
        EACH (parts, i) {
            Json *part = at(parts, i);
            list_row(rows, text(find_id(styles, text(part, "style")), "label"),
                     "Edit this component and refit the surrounding unit.");
        }
        int n = visiting_specs() ? 0 : choose_item(NULL, L"Mulled Unit", rows, 0, L"Edit");
        drop(rows);
        if (n == 0) {
            const Setting f[] = {
                {L"Placement", "offset", L"Center from wall start", DISTANCE, 0, 0, length(vec(w))}};
            Inspector ui = {L"Mulled Unit", draft, f, 1};
            apply = inspect_settings(&ui);
        } else if (n > 0) {
            apply = configure_opening(at(parts, n - 1), w, -2);
            if (apply)
                layout_unit(draft);
        }
    } else
        apply = configure_opening(draft, w, -1);
    if (apply) {
        double lo, hi;
        wall_stretch(plan(), w, num(o, "offset"), &lo, &hi);
        double width = num(draft, "width"), height = num(draft, "height"), sill = num(draft, "sill");
        bool fit = clamp_opening(w, draft, lo, hi);
        if (visiting_specs() &&
            (fabs(width - num(draft, "width")) > .001 || fabs(height - num(draft, "height")) > .001 ||
             fabs(sill - num(draft, "sill")) > .001))
            fit = false;
        fit = fit && place_opening(plan(), w, draft, num(draft, "offset"));
        if (fit) {
            Json *old = get(o, "treatments"), *next = get(draft, "treatments");
            // Changing the blind style restores that style's usual drop unless
            // the user supplied a new percentage in the same edit.
            if (next && old && !SAME(text(old, "blinds"), text(next, "blinds")) &&
                fabs(number(old, "lowered", -1) - number(next, "lowered", -1)) < 1e-6)
                unset(next, "lowered");
            if (next && (!*text(next, "blinds") || is(next, "blinds", "none")) &&
                (!*text(next, "curtains") || is(next, "curtains", "none")))
                unset(draft, "treatments");
            unset(o, "treatments");
            merge_fields(o, draft);
        }
        changed(fit);
    }
    drop(draft);
    return true;
}
