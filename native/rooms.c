#include "desktop.h"
#include <ctype.h>

V room_dimensions(const Room *room) {
    V u = v(1, 0);
    double longest = 0;
    for (int i = 0; i < room->n; i++) {
        V e = sub(room->p[(i + 1) % room->n], room->p[i]);
        if (length(e) > longest + .000001) {
            longest = length(e);
            u = unit(e);
        }
    }
    if (fabs(u.x) < fabs(u.y) - 1e-9)
        u = perp(u);
    Bounds b = {0};
    for (int i = 0; i < room->n; i++)
        include(&b, v(dot(room->p[i], u), dot(room->p[i], perp(u))));
    return sub(b.hi, b.lo);
}
Bounds room_bounds(const Room *r) {
    Bounds b = {0};
    for (int i = 0; i < r->n; i++)
        include(&b, r->p[i]);
    return b;
}
static bool room_choice(const char *values, const char *name) {
    if (!*name || strchr(name, '|'))
        return false;
    size_t n = strlen(name);
    for (const char *p = values; p && *p;) {
        if (!strncmp(p, name, n) && (!p[n] || p[n] == '|'))
            return true;
        p = strchr(p, '|');
        if (p)
            p++;
    }
    return false;
}
static Json *profile(Library lib, Json *p, const char *key) {
    Json *types = get(lib.data, "rooms"), *base = find_id(types, *key ? key : "unspecified");
    if (base)
        return base;
    const char *from = text(get(get(p, "roomTypeEdits"), key), "from");
    return *from ? find_id(types, from) : NULL;
}
const char *room_function(Library lib, Json *p, Json *tag) {
    if (!lib.data)
        lib = app.lib;
    const char *key = *text(tag, "type") ? text(tag, "type") : "unspecified";
    const char *fn = text(get(get(p, "roomTypeEdits"), key), "fn");
    if (!*fn)
        fn = text(profile(lib, p, key), "fn");
    if (!*fn && room_choice("garage|deck|porch|court|attic|slab|open-below|balcony", key))
        fn = key;
    return *fn ? fn : "interior";
}
const char *room_kind(Library lib, Json *p, Json *tag) {
    const char *fn = room_function(lib, p, tag);
    if (SAME(fn, "deck") || SAME(fn, "court") || SAME(fn, "balcony"))
        return "exterior";
    return fn;
}
static const char *type_name(Library lib, Json *p, const char *key) {
    const char *label = text(get(get(p, "roomTypeEdits"), key), "label");
    if (*label)
        return label;
    label = text(profile(lib, p, key), "label");
    return *label ? label : "Room";
}
const char *room_name(Library lib, Json *p, Json *tag) {
    if (*text(tag, "name"))
        return text(tag, "name");
    const char *type = text(tag, "type");
    return *type && !SAME(type, "unspecified") ? type_name(lib, p, type) : "Room";
}
bool room_counts(Library lib, Json *p, Json *tag, bool conditioned) {
    const char *key = text(tag, "type"), *field0 = conditioned ? "conditioned" : "living";
    Json *edit = get(get(p, "roomTypeEdits"), key), *type = profile(lib, p, key);
    const char *kind = room_kind(lib, p, tag);
    bool value = SAME(kind, "interior") || (conditioned && SAME(kind, "open-below"));
    if (!get(edit, "fn"))
        value = option(type, field0, value);
    return option(tag, conditioned ? "conditioned" : "livingArea", option(edit, field0, value));
}
void format_room_size(char out[160], V size, Units u) {
    if (u == FEET) {
        double w = round(size.x), h = round(size.y);
        snprintf(out, 160, "%.0f'-%.0f\" x %.0f'-%.0f\"", floor(w / 12), fmod(w, 12), floor(h / 12),
                 fmod(h, 12));
    } else if (u == INCHES)
        snprintf(out, 160, "%.0f\" x %.0f\"", round(size.x), round(size.y));
    else if (u == METERS)
        snprintf(out, 160, "%.2f x %.2f m", size.x * .0254, size.y * .0254);
    else {
        double scale = u == MM ? 25.4 : 2.54;
        snprintf(out, 160, "%.0f x %.0f %s", round(size.x * scale), round(size.y * scale),
                 u == MM ? "mm" : "cm");
    }
}
static bool show_part(Json *options, Json *type, Json *defaults, const char *part) {
    return option(options, part, option(get(type, "labelParts"), part, option(defaults, part, true)));
}
/* Keep the line storage in the caller's buffer. The same label may be used
   to draw a plan or a camera-facing card on another floor. */
void room_caption_lines(const Room *r, bool three, RoomCaption *out) {
    *out = (RoomCaption){0};
    Json *p = plan(), *tag = r->tag, *spec = get(tag, "labelSpec"), *options = get(tag, "labelOptions");
    Json *type = get(get(p, "roomTypeEdits"), text(tag, "type")), *defaults = get(settings(p), "roomLabels");
    bool labels = three || object_visible(p, tag, "room-labels", false);
    bool dims = three || object_visible(p, tag, "room-dims", false);
    if (!option(options, "show", true) || (!labels && !dims))
        return;
    bool unnamed = (!*text(tag, "type") || is(tag, "type", "unspecified")) && !*text(tag, "name");
    const char *custom = text(spec, "text");
    custom += strspn(custom, " \t\r\n");
    if (unnamed && !*custom && !is(defaults, "unspecified", "size"))
        return;
    out->anchor = xy(spec);
    if (!flag(spec, "absolute") || !get(spec, "x") || !get(spec, "y"))
        out->anchor = add(r->label, out->anchor);
    out->height = clamp(number(spec, "size", number(defaults, "size", 9)), .1, 120);
    if (labels && (*custom || (!unnamed && show_part(options, type, defaults, "name")))) {
        const char *label = *custom ? custom : room_name(app.lib, p, tag);
        snprintf(out->name, sizeof out->name, "%s", label);
        if (!*custom && flag(defaults, "uppercase")) {
            wchar_t unicode[1024];
            wide(unicode, COUNT(unicode), out->name);
            CharUpperBuffW(unicode, (DWORD)wcslen(unicode));
            WideCharToMultiByte(CP_UTF8, 0, unicode, -1, out->name, COUNT(out->name), NULL, NULL);
        }
        char *save = NULL;
        for (char *row = strtok_s(out->name, "\r\n", &save); row && out->n < 10;
             row = strtok_s(NULL, "\r\n", &save)) {
            if (row[strspn(row, " \t")])
                out->lines[out->n++] = row;
        }
    }
    out->names = out->n;
    if (dims && show_part(options, type, defaults, "dims")) {
        format_room_size(out->measure, room_dimensions(r), units(p));
        out->lines[out->n++] = out->measure;
    }
    if (labels && show_part(options, type, defaults, "area")) {
        format_area(out->area, is(defaults, "areaKind", "standard") ? r->standard_area : r->area, units(p));
        out->lines[out->n++] = out->area;
    }
}
static int compare_types(const void *a, const void *b) {
    Json *x = *(Json *const *)a, *y = *(Json *const *)b;
    double d = number(x, "order", 500) - number(y, "order", 500);
    return d < 0 ? -1 : d > 0 ? 1 : _stricmp(text(x, "label"), text(y, "label"));
}
static void resolved_type(Json *rows, const char *key, Json *base, Json *edit, bool custom) {
    if (flag(edit, "deleted"))
        return;
    Json *r = push(rows, base ? copy(base) : node(OBJECT));
    if (custom) {
        setbool(r, "builtin", false);
        setbool(r, "custom", true);
        setnum(r, "order", 500);
    }
    merge_fields(r, edit);
    setstr(r, "id", key);
    if (!*text(r, "label"))
        setstr(r, "label", key);
    if (!*text(r, "fn"))
        setstr(r, "fn", "interior");
    const char *fn = text(r, "fn");
    setstr(r, "kind", room_choice("deck|court|balcony", fn) ? "exterior" : fn);
    if (!get(edit, "living"))
        setbool(r, "living", SAME(fn, "interior"));
    if (!get(edit, "conditioned"))
        setbool(r, "conditioned", SAME(fn, "interior") || SAME(fn, "open-below"));
}
static Json *plan_room_types(Json *p) {
    Json *result = node(ARRAY), *types = get(app.lib.data, "rooms"), *edits = get(p, "roomTypeEdits");
    EACH (types, i) {
        Json *t = at(types, i);
        resolved_type(result, id(t), t, get(edits, id(t)), false);
    }
    EACH (edits, i) {
        Json *o = at(edits, i);
        if (!o->key || find_id(types, o->key) || o->kind != OBJECT)
            continue;
        resolved_type(result, o->key, profile(app.lib, p, o->key), o, true);
    }
    if (count(result) > 1)
        qsort(result->child, (size_t)count(result), sizeof *result->child, compare_types);
    return result;
}
Json *room_types(void) {
    return plan_room_types(plan());
}
static void reset_type_moldings(Json *tag) {
    unset(tag, "moldingList");
    unset(tag, "moldings");
}
static void sync_type(Json *p, Json *tag, const char *key) {
    Json *type = profile(app.lib, p, key), *edit = get(get(p, "roomTypeEdits"), key);
    if (!type && !edit && !SAME(key, "unspecified"))
        return;
    Json *mats = get(p, "materials"), *prior = get(tag, "typeApplied");
    bool same = is(prior, "type", key);
    if (!prior && SAME(key, "unspecified"))
        return;
    if (same && flag(type, "foreign"))
        return;
    Json *applied = same ? prior : node(OBJECT);
    if (!same)
        setstr(applied, "type", key);
    const char *slots[] = {"floor", "ceiling"};
    for (int i = 0; i < COUNT(slots); i++) {
        const char *slot = slots[i];
        char name[768];
        int len = snprintf(name, sizeof name, "%s:%s", id(tag), slot);
        if (len >= COUNT(name) || len < 0)
            continue;
        const char *current = text(mats, name), *prev = text(prior, slot);
        /* A finish differing from the last type default belongs to the user. */
        if ((same || get(mats, name)) && !SAME(current, prev))
            continue;
        const char *want = text(get(edit, slot) ? edit : type, slot);
        if (flag(type, "foreign") && !get(edit, slot) && !SAME(key, "unspecified"))
            want = current;
        if (same && SAME(prev, want))
            continue;
        if (*want) {
            if (!SAME(current, want))
                setstr(mats, name, want);
            setstr(applied, slot, want);
        } else {
            unset(mats, name);
            unset(applied, slot);
        }
    }
    if (!same) {
        if (prior)
            reset_type_moldings(tag);
        put(tag, "typeApplied", applied);
    }
}
void assign_room_type(Json *tag, const char *key) {
    if (!tag || !*key)
        return;
    Json *p = plan();
    bool automatic = !*text(tag, "name") || is(tag, "name", "Room") ||
                     is(tag, "name", type_name(app.lib, p, text(tag, "type")));
    if (automatic)
        unset(tag, "name");
    if (!is(tag, "type", key))
        reset_type_moldings(tag);
    setstr(tag, "type", key);
    sync_type(p, tag, text(tag, "type"));
    if (!is(tag, "type", "unspecified")) {
        Json *options = get(tag, "labelOptions");
        if (!option(options, "show", true))
            unset(options, "show");
        if (!count(options))
            unset(tag, "labelOptions");
    }
}
static void numeric_room_option(Json *o, const char *key, double lo, double hi) {
    Json *x = get(o, key);
    if (!x)
        return;
    if (x->kind != NUMBER || !isfinite(x->number))
        unset(o, key);
    else if (x->number < lo || x->number > hi)
        setnum(o, key, clamp(x->number, lo, hi));
}
static void clean_room_options(Json *tag) {
    const char *fields[] = {"structure", "ceiling", "labelOptions", "labelSpec", "typeApplied"};
    for (int i = 0; i < COUNT(fields); i++) {
        Json *x = get(tag, fields[i]);
        if (x && x->kind != OBJECT)
            unset(tag, fields[i]);
    }
    Json *old = get(tag, "floorOffset");
    if (old) {
        if (old->kind == NUMBER)
            setnum(ensure(tag, "structure", OBJECT), "floorOffset", old->number);
        unset(tag, "floorOffset");
    }
    Json *s = get(tag, "structure"), *c = get(tag, "ceiling");
    numeric_room_option(s, "floorOffset", -120, 120);
    numeric_room_option(s, "floorFinish", 0, 12);
    if (fabs(num(s, "floorOffset")) < 1e-6)
        unset(s, "floorOffset");
    if (s && !count(s))
        unset(tag, "structure");
    const char *bools[] = {"roofOver", "conditioned", "livingArea"};
    for (int i = 0; i < COUNT(bools); i++) {
        Json *x = get(tag, bools[i]);
        if (x && x->kind != J_BOOL)
            unset(tag, bools[i]);
    }
    const char *parts[] = {"show", "name", "dims", "area"};
    Json *options = get(tag, "labelOptions");
    for (int i = 0; i < COUNT(parts); i++) {
        Json *x = get(options, parts[i]);
        if (x && x->kind != J_BOOL)
            unset(options, parts[i]);
    }
    if (!count(options))
        unset(tag, "labelOptions");
    Json *label = get(tag, "labelSpec");
    numeric_room_option(label, "x", -1e7, 1e7);
    numeric_room_option(label, "y", -1e7, 1e7);
    numeric_room_option(label, "angle", -360, 360);
    numeric_room_option(label, "size", .1, 120);
    if (flag(label, "absolute") && (!get(label, "x") || !get(label, "y")))
        unset(label, "absolute");
    if (!c)
        return;
    if (!room_choice("flat|vaulted|cathedral|tray|coffered|none", text(c, "type")))
        setstr(c, "type", "flat");
    if (get(c, "direction") && !room_choice("auto|x|y", text(c, "direction")))
        unset(c, "direction");
    if (get(c, "traySides") && !room_choice("vertical|sloped", text(c, "traySides")))
        unset(c, "traySides");
    numeric_room_option(c, "height", 24, 600);
    numeric_room_option(c, "finish", 0, 48);
    numeric_room_option(c, "pitch", 0, 24);
    numeric_room_option(c, "trayInset", 1, 240);
    numeric_room_option(c, "trayRise", 1, 72);
    numeric_room_option(c, "cofferSpacing", 12, 240);
    numeric_room_option(c, "beamWidth", 1, 24);
    numeric_room_option(c, "beamDepth", 1, 36);
    const char *flags[] = {"flip", "trayCrown", "followRoof", "trayRecess", "adjustWalls"};
    for (int i = 0; i < COUNT(flags); i++) {
        Json *x = get(c, flags[i]);
        if (x && x->kind != J_BOOL)
            unset(c, flags[i]);
    }
}
static bool plane_point(Json *p) {
    return fabs(number(p, "x", 1e8)) < 1e7 && fabs(number(p, "y", 1e8)) < 1e7;
}
static void normalize_ceiling_planes(Json *p) {
    Json *planes = get(p, "ceilingPlanes");
    for (int i = count(planes) - 1; i >= 0; i--) {
        Json *o = at(planes, i);
        if (!*id(o) || !find_id(get(p, "levels"), text(o, "levelId")) || !plane_point(get(o, "a")) ||
            !plane_point(get(o, "b")) || !plane_point(get(o, "up")) || length(vec(o)) < 1) {
            remove_at(planes, i);
            continue;
        }
        V u = pt(o, "up");
        if (fabs(length(u) - 1) > 1e-7)
            setpt(o, "up", length(u) < 1e-7 ? perp(unit(vec(o))) : unit(u));
        setnum(o, "depth", clamp(number(o, "depth", 120), 1, 1e7));
        setnum(o, "height", clamp(number(o, "height", 96), 12, 1200));
        setnum(o, "pitch", clamp(number(o, "pitch", 4), 0, 24));
    }
}
void normalize_room_tags(Json *p) {
    normalize_ceiling_planes(p);
    Json *tags = get(p, "roomTags"), *edits = get(p, "roomTypeEdits");
    if (edits && edits->kind != OBJECT) {
        unset(p, "roomTypeEdits");
        edits = NULL;
    }
    EACH (edits, i) {
        Json *e = at(edits, i);
        if (get(e, "fn") &&
            !room_choice("interior|garage|porch|slab|deck|balcony|court|attic|open-below", text(e, "fn")))
            unset(e, "fn");
    }
    EACH (tags, i) {
        Json *tag = at(tags, i);
        clean_room_options(tag);
        const char *key = text(tag, "type");
        if (*key && flag(get(edits, key), "deleted")) {
            unset(tag, "type");
            key = "unspecified";
        }
        if (*id(tag) && app.lib.data)
            sync_type(p, tag, *key ? key : "unspecified");
    }
}
double room_floor_offset(Json *tag) {
    return number(tag, "floorOffset", num(get(tag, "structure"), "floorOffset"));
}
double room_wall_height(const Faces *f, int index, double fallback) {
    if (index < 0 || index >= f->n)
        return fallback;
    const Room *r = f->room + index;
    double result = 1e10;
    for (int i = 0; r->edges && i < r->n; i++) {
        Stretch e = f->edge[r->edges[i] / 2];
        Json *w = e.wall;
        if (is(w, "kind", "divider") || is(w, "kind", "railing") || is(w, "kind", "deck-railing"))
            continue;
        double d = dist(pt(w, "a"), e.a);
        result = fmin(result, wall_top(w, d));
    }
    return result < 1e10 ? result : fallback;
}
double ceiling_base(const Faces *f, int index, double fallback) {
    if (index < 0 || index >= f->n)
        return fallback;
    double height = num(get(f->room[index].tag, "ceiling"), "height");
    return height > 0 ? height : room_wall_height(f, index, fallback);
}
bool living_room_area(const Faces *f, int index, Json *level) {
    return room_living(plan(), f, index, level);
}
bool room_living(Json *p, const Faces *f, int index, Json *level) {
    if (index < 0 || index >= f->n)
        return false;
    Json *tag = f->room[index].tag;
    return option(tag, "livingArea",
                  room_counts(app.lib, p, tag, false) &&
                      room_wall_height(f, index, number(level, "height", 96)) >= 48);
}
static bool has_words(const char *value, const char *words) {
    const char *word = words;
    while (*word) {
        size_t len = strcspn(word, "|");
        const char *p = value;
        while (*p) {
            if ((p == value || p[-1] == ' ') && !strncmp(p, word, len) && (!p[len] || p[len] == ' '))
                return true;
            p++;
        }
        word += len;
        if (*word)
            word++;
    }
    return false;
}
static void evidence_words(char *out, size_t cap, size_t *n, const char *part) {
    for (; *part && *n + 2 < cap; part++) {
        unsigned char ch = (unsigned char)*part;
        if (ch < 128 && isalnum(ch))
            out[(*n)++] = (char)tolower(ch);
        else if (*n && out[*n - 1] != ' ')
            out[(*n)++] = ' ';
    }
    if (*n && out[*n - 1] != ' ' && *n + 1 < cap)
        out[(*n)++] = ' ';
    out[*n] = 0;
}
static const char *room_suggestion(Faces *faces, int index, const char *level, char reason[512]) {
    if (index < 0 || index >= faces->n)
        return NULL;
    Room r = faces->room[index];
    Json *items = get(plan(), "objects"), *ops = get(plan(), "openings");
    int count0 = 0, cabinets = 0, sinks = 0, doors = 0, external = 0;
    double area = r.area / 144;
    V d = room_dimensions(&r);
    double small = fmin(d.x, d.y);
    enum { CAR, TOILET, BATH, BED, COOK, LAUNDRY, ROD, SHELF, DINING, LIVING, OFFICE, GYM, MECH };
    static const char *const patterns[] = {
        "car|cars|truck|suv|vehicle|automobile|sedan|minivan|pickup",
        "toilet|toilets|wc|water closet|bidet",
        "tub|bathtub|bath tub|shower|showers|soaking",
        "bed|beds|bunk|daybed|crib|headboard",
        "range|stove|cooktop|oven|ovens|refrigerator|fridge|dishwasher|microwave|kitchen",
        "washer|dryer|washing machine|laundry",
        "closet|hanging rod|clothes rod|wardrobe",
        "shelving|shelf|shelves",
        "dining|dinette|buffet|sideboard|china cabinet",
        "sofa|couch|sectional|loveseat|love seat|recliner|armchair|television|tv|fireplace|piano",
        "desk|office|bookcase|bookshelf|filing|file cabinet|workstation",
        "treadmill|elliptical|exercise|weight|weights|rowing|gym|bench press",
        "furnace|water heater|boiler|air handler|hvac|electrical panel|breaker panel"};
    static const char *const exclude[] = {NULL,
                                          NULL,
                                          "tub chair|shower curtain rod",
                                          "bedside|bed bench|flower bed|bedding|truck bed",
                                          "toy",
                                          "dishwasher",
                                          NULL,
                                          "bookshelf|bookshelves|bookcase|wall shelf|floating shelf"};
    const char *found[COUNT(patterns)] = {0};
    bool primary = false, tub = false, shower = false;
    EACH (items, i) {
        Json *o = at(items, i);
        if (!is(o, "levelId", level) || !inside(xy(o), r.p, r.n))
            continue;
        Json *def = definition(app.lib, o), *keywords = get(def, "keywords");
        const char *name = *text(def, "name") ? text(def, "name") : text(o, "catalogId"),
                   *label = text(o, "label");
        const char *category = text(def, "category"), *last = strrchr(category, '/');
        char words[8192] = {0};
        size_t used = 0;
        evidence_words(words, sizeof words, &used, label);
        evidence_words(words, sizeof words, &used, name);
        evidence_words(words, sizeof words, &used, last ? last + 1 : category);
        EACH (keywords, k)
            evidence_words(words, sizeof words, &used, str(at(keywords, k)));
        count0++;
        for (int j = 0; j < COUNT(patterns); j++) {
            if (found[j] || !has_words(words, patterns[j]) ||
                (j < COUNT(exclude) && exclude[j] && has_words(words, exclude[j])))
                continue;
            found[j] = *label ? label : name;
            if (j == BED)
                primary = has_words(words, "king") || (area >= 200 && has_words(words, "queen"));
        }
        tub |= has_words(words, "tub|bathtub");
        shower |= has_words(words, "shower");
        if (has_words(words, "sink|vanity|lavatory|basin"))
            sinks++;
        if (!_strnicmp(category, "Cabinets", 8) && (!category[8] || category[8] == '/') &&
            !has_words(words, "vanity") && _stricmp(category, "Cabinets/Bath") != 0)
            cabinets++;
    }
    EACH (ops, k) {
        Json *o = at(ops, k);
        if (is(o, "kind", "window"))
            continue;
        Json *w = host(plan(), o);
        if (!w)
            continue;
        V pos = along(w, num(o, "offset"));
        for (int j = 0; j < r.n; j++) {
            Stretch e = faces->edge[r.edges[j] / 2];
            if (w != e.wall || dist(pos, closest(pos, e.a, e.b)) > 1e-6)
                continue;
            doors++;
            if (is(o, "kind", "door") && (e.left < 0 || e.right < 0))
                external++;
            break;
        }
    }
    int source = -1;
    const char *type = NULL;
    if (found[CAR]) {
        source = CAR;
        type = "garage";
    } else if (found[TOILET] || found[BATH]) {
        if (!found[BATH]) {
            source = TOILET;
            type = "half-bath";
        } else {
            snprintf(reason, 512, "%s%s%s", found[TOILET] ? found[TOILET] : "", found[TOILET] ? " + " : "",
                     found[BATH]);
            return (tub && shower) || sinks >= 2 || (area >= 100 && found[TOILET]) ? "primary-bath" : "bath";
        }
    } else if (found[BED]) {
        source = BED;
        type = primary ? "primary-bedroom" : "bedroom";
    } else if (found[COOK] || cabinets >= 3) {
        if (!found[COOK]) {
            snprintf(reason, 512, "%d cabinets", cabinets);
            return "kitchen";
        }
        source = COOK;
        type = "kitchen";
    } else if (found[LAUNDRY]) {
        source = LAUNDRY;
        type = "laundry";
    } else if ((found[ROD] && area <= 150) || (found[SHELF] && area < 50)) {
        source = found[ROD] ? ROD : SHELF;
        type = area >= 36 && small >= 60 ? "walk-in-closet" : "closet";
    } else {
        static const char *const names[] = {"dining", "living", "office", "gym", "mechanical"};
        for (int j = DINING; j <= MECH; j++)
            if (found[j]) {
                source = j;
                type = names[j - DINING];
                break;
            }
    }
    if (type) {
        snprintf(reason, 512, "%s", found[source]);
        return type;
    }
    if (small > 0 && small <= 78 && fmax(d.x, d.y) / small >= 2.2 && doors >= 2) {
        snprintf(reason, 512, "Long and narrow, %d doors", doors);
        return "hall";
    }
    if (area > 0 && area < 36 && doors <= 1 && small >= 18) {
        strcpy(reason, "Small room");
        return "closet";
    }
    if (external && area <= 100 && !count0) {
        strcpy(reason, "Exterior door in a small room");
        return "entry";
    }
    return NULL;
}
const char *infer_room(Faces *faces, int index, const char *level) {
    char reason[512];
    return room_suggestion(faces, index, level, reason);
}

/* Selection must not dirty the plan. An unnamed room needs a real tag only
   when the user edits it. Its temporary identity lasts until the next
   rebuild of the floor's room graph. */
bool automatic_room(Json *o) {
    Json *refs = get(app.room_refs, "roomTags");
    EACH (refs, i)
        if (at(refs, i) == o)
            return true;
    return false;
}
void clear_room_references(void) {
    if (!app.room_refs)
        return;
    for (int i = selection_count() - 1; i >= 0; i--)
        if (automatic_room(selected_at(i)))
            toggle_selection(selected_at(i));
    if (automatic_room(app.picked_owner))
        app.picked_owner = NULL;
    drop(app.room_refs);
    app.room_refs = NULL;
}
int room_index(Json *tag) {
    if (!tag)
        return room_at(&app.faces, app.mouse);
    if (automatic_room(tag))
        return room_at(&app.faces, pt(tag, "at"));
    for (int i = 0; i < app.faces.n; i++)
        if (app.faces.room[i].tag == tag)
            return i;
    return -1;
}
static Json *temporary_tag(const Room *r) {
    Json *tags = get(app.room_refs, "roomTags");
    EACH (tags, i) {
        Json *t = at(tags, i);
        if (here(t) && dist(pt(t, "at"), r->label) < 1e-6)
            return t;
    }
    return NULL;
}
Json *room_at_point(V pos) {
    int index = room_at(&app.faces, pos);
    if (index < 0)
        return NULL;
    Json *tag = app.faces.room[index].tag;
    if (!object_visible(plan(), tag, "rooms", false) || layer_locked(object_layer(plan(), tag, "rooms")) ||
        item_locked(tag))
        return NULL;
    return room_reference(index);
}
Json *room_reference(int index) {
    if (index < 0 || index >= app.faces.n)
        return NULL;
    Room *r = app.faces.room + index;
    if (r->tag)
        return r->tag;
    Json *tag = temporary_tag(r);
    if (!tag) {
        if (!app.room_refs)
            app.room_refs = node(OBJECT);
        tag = create(app.room_refs, "roomTags", level_id());
        setpt(tag, "at", r->label);
    }
    return tag;
}
Json *stored_room(int index) {
    if (index < 0 || index >= app.faces.n)
        return NULL;
    Room *r = app.faces.room + index;
    if (r->tag)
        return r->tag;
    Json *temp = temporary_tag(r);
    Json *tag = temp ? push(get(plan(), "roomTags"), copy(temp)) : create(plan(), "roomTags", level_id());
    setpt(tag, "at", r->label);
    if (temp) {
        if (app.sel == temp)
            app.sel = tag;
        for (int i = 0; i < app.others_count; i++)
            if (app.others[i] == temp)
                app.others[i] = tag;
    }
    return r->tag = tag;
}

static const char *room_paint(Faces *faces, Stretch e, bool right) {
    int room = right ? e.right : e.left;
    const char *ref = room < 0 ? "outside" : id(faces->room[room].tag);
    char slot[512];
    snprintf(slot, sizeof slot, "%s@%s", right ? "right" : "left", ref);
    return surface_override(plan(), e.wall, slot);
}
static void copy_side(Json *clip, Json *w, bool right, const char *material0) {
    char key[768];
    snprintf(key, sizeof key, "%s:%s", id(w), right ? "right" : "left");
    Json *m = get(clip, "materials");
    if (*material0)
        setstr(m, key, material0);
    else
        unset(m, key);
}
static bool room_picked(const Faces *f, int index) {
    return index >= 0 && selected(f->room[index].tag ? f->room[index].tag : temporary_tag(f->room + index));
}
static bool room_edge(const Faces *f, Stretch e) {
    return room_picked(f, e.left) || room_picked(f, e.right);
}
bool room_selected(int index) {
    return index < app.faces.n && room_picked(&app.faces, index);
}
static void clip_stretch(Json *clip, Json *w, V a, V b, const char *left, const char *right) {
    V u = unit(vec(w));
    double start = clamp(dot(sub(a, pt(w, "a")), u), 0, length(vec(w)));
    double end = clamp(dot(sub(b, pt(w, "a")), u), 0, length(vec(w)));
    if (end - start < .5)
        return;
    Json *piece = create(clip, "walls", text(w, "levelId"));
    EACH (w, i) {
        Json *prop = at(w, i);
        if (!SAME(prop->key, "id"))
            put(piece, prop->key, copy(prop));
    }
    setpt(piece, "a", along(w, start));
    setpt(piece, "b", along(w, end));
    if (get(w, "heightB")) {
        setnum(piece, "height", wall_top(w, start));
        setnum(piece, "heightB", wall_top(w, end));
    }
    if (start > 1e-5 || end < length(vec(w)) - 1e-5)
        unset(piece, "curve");
    clip_appearance(clip, "walls", w, piece);
    copy_side(clip, piece, false, left);
    copy_side(clip, piece, true, right);
    Json *ops = get(plan(), "openings"), *dest = get(clip, "openings");
    EACH (ops, i) {
        Json *o = at(ops, i);
        double offset = num(o, "offset");
        if (!is(o, "wallId", id(w)) || offset < start - 1e-6 || offset > end + 1e-6)
            continue;
        Json *opening = find_id(dest, id(o));
        if (!opening) {
            opening = push(dest, copy(o));
            clip_appearance(clip, "openings", o, opening);
        } else if (!is(opening, "wallId", id(w)))
            continue;
        setstr(opening, "wallId", id(piece));
        setnum(opening, "offset", offset - start);
    }
}
static bool enclosed_by_selection(const Faces *f, const Room *r) {
    if (!r->edges || r->n < 3)
        return false;
    for (int j = 0; j < r->n; j++)
        if (!selected(f->edge[r->edges[j] / 2].wall))
            return false;
    return true;
}
void follow_room_walls(Transform t) {
    for (int i = 0; i < app.faces.n; i++) {
        Room *r = app.faces.room + i;
        if (r->tag && !selected(r->tag) && enclosed_by_selection(&app.faces, r))
            transform_item(r->tag, t);
    }
}
/* A shared wall may border several rooms. Copy only the runs bordering
   selected rooms and separate adjoining runs where a finish changes. */
void copy_room_walls(Json *clip) {
    Faces *f = &app.faces;
    Json *walls = get(clip, "walls"), *tags = get(clip, "roomTags");
    for (int i = 0; i < selection_count(); i++)
        if (automatic_room(selected_at(i)))
            push(tags, copy(selected_at(i)));
    if (!count(walls) && !count(tags))
        return;
    if (count(tags) == selection_count() && count(tags))
        setbool(clip, "roomOnly", true);
    for (int i = 0; i < f->n; i++) {
        Room *r = f->room + i;
        if (!r->tag)
            continue;
        Json *tag = find_id(tags, id(r->tag));
        if (!tag && count(walls) && enclosed_by_selection(f, r)) {
            tag = push(tags, copy(r->tag));
            clip_appearance(clip, "roomTags", r->tag, tag);
        }
        if (tag)
            setpt(tag, "at", r->label);
    }
    for (int i = 0; i < f->edges;) {
        Json *w = f->edge[i].wall;
        int end = i + 1;
        while (end < f->edges && f->edge[end].wall == w)
            end++;
        if (selected(w)) {
            int best = i;
            for (int k = i + 1; k < end; k++)
                if (dist(f->edge[k].a, f->edge[k].b) > dist(f->edge[best].a, f->edge[best].b))
                    best = k;
            for (int k = 0; k < 2; k++)
                copy_side(clip, w, k != 0, room_paint(f, f->edge[best], k != 0));
            i = end;
            continue;
        }
        while (i < end) {
            Stretch e = f->edge[i++];
            if (!room_edge(f, e))
                continue;
            const char *left = room_paint(f, e, false), *right = room_paint(f, e, true);
            while (i < end) {
                Stretch next = f->edge[i];
                if (dist(e.b, next.a) > .001 || !room_edge(f, next) ||
                    !SAME(left, room_paint(f, next, false)) || !SAME(right, room_paint(f, next, true)))
                    break;
                e.b = next.b;
                i++;
            }
            clip_stretch(clip, w, e.a, e.b, left, right);
        }
    }
}

static Json *ensure_tag(Room *r, const char *level) {
    if (!r->tag) {
        if (app.room_refs && SAME(level_id(), level))
            for (int i = 0; i < app.faces.n; i++)
                if (app.faces.room + i == r)
                    return stored_room(i);
        r->tag = create(plan(), "roomTags", level);
        setpt(r->tag, "at", r->label);
    }
    return r->tag;
}
static void auto_rooms(void) {
    Json *levels = get(plan(), "levels"), *rows = node(ARRAY);
    EACH (levels, i) {
        Json *l = at(levels, i);
        Faces f = detect(plan(), id(l));
        for (int j = 0; j < f.n; j++) {
            Room *r = f.room + j;
            if (*text(r->tag, "type") && !is(r->tag, "type", "unspecified"))
                continue;
            char reason[512];
            const char *key = room_suggestion(&f, j, id(l), reason);
            if (!key)
                continue;
            char caption[1024], size[160];
            format_room_size(size, room_dimensions(r), units(plan()));
            snprintf(caption, sizeof caption, "%s   /   %s   (%s)", text(l, "name"),
                     type_name(app.lib, plan(), key), size);
            Json *row = list_row(rows, caption, reason);
            setstr(row, "type", key);
            setstr(row, "levelId", id(l));
            setstr(row, "tag", id(r->tag));
            setpt(row, "at", r->label);
        }
        free_faces(&f);
    }
    if (!count(rows)) {
        drop(rows);
        notice(L"No unnamed rooms matched the available furniture, fixtures or room shapes.");
        return;
    }
    list_row(rows, "Apply all suggestions", "Apply all the suggestions above as one undo step.");
    int index = choose_item(NULL, L"Auto-Name Rooms", rows, count(rows) - 1, L"Apply");
    if (index >= 0) {
        for (int i = 0; i < count(rows) - 1; i++) {
            if (index != count(rows) - 1 && i != index)
                continue;
            Json *r = at(rows, i), *tag = find_id(get(plan(), "roomTags"), text(r, "tag"));
            if (!tag) {
                tag = create(plan(), "roomTags", text(r, "levelId"));
                setpt(tag, "at", pt(r, "at"));
            }
            assign_room_type(tag, text(r, "type"));
        }
        changed(true);
    }
    drop(rows);
}
static void accumulate(Json *row, const char *field0, double amount) {
    setnum(row, field0, num(row, field0) + amount);
}
Json *room_summary(void) {
    Json *result = node(OBJECT), *floors = put(result, "floors", node(ARRAY)), *levels = get(plan(), "levels");
    EACH (levels, i) {
        Json *l = at(levels, i), *floor0 = push(floors, node(OBJECT)),
             *rooms = put(floor0, "rooms", node(ARRAY));
        setstr(floor0, "id", id(l));
        setstr(floor0, "name", text(l, "name"));
        Faces f = detect(plan(), id(l));
        for (int j = 0; j < f.n; j++) {
            Room *r = f.room + j;
            Json *tag = r->tag, *row = push(rooms, node(OBJECT));
            setstr(row, "name", room_name(app.lib, plan(), tag));
            const char *kind = room_kind(app.lib, plan(), tag);
            char dims[160];
            format_room_size(dims, room_dimensions(r), units(plan()));
            setstr(row, "dims", dims);
            setstr(row, "kind", kind);
            setstr(row, "type", text(tag, "type"));
            setstr(row, "id", id(tag));
            setpt(row, "at", r->label);
            bool living = living_room_area(&f, j, l);
            bool conditioned = room_counts(app.lib, plan(), tag, true);
            bool opening = SAME(kind, "open-below");
            double area = r->standard_area;
            setnum(row, "interior", r->area);
            setnum(row, "standard", area);
            setnum(row, "living", living ? area : 0);
            setnum(row, "conditioned", conditioned ? area : 0);
            // A room open to the floor below can be conditioned, but
            // contributes no floor area to the room-function totals.
            const char *group = living ? "living"
                                : SAME(kind, "garage") || SAME(kind, "porch") || SAME(kind, "exterior")
                                    ? kind
                                    : "other";
            Json *totals[] = {floor0, result};
            for (int k = 0; k < COUNT(totals); k++) {
                if (conditioned)
                    accumulate(totals[k], "conditioned", area);
                if (!opening) {
                    accumulate(totals[k], "interior", r->area);
                    accumulate(totals[k], "standard", area);
                    accumulate(totals[k], group, area);
                }
            }
        }
        free_faces(&f);
    }
    return result;
}
typedef struct {
    DialogLayout layout;
    Json *summary, *floors, *choice;
    int level;
    bool filling;
} AreaReport;
static const char *const floor_titles[] = {"Floor",       "Living Area",         "Garage",
                                           "Porches",     "Decks & Patios",      "Other",
                                           "Conditioned", "Interior (all rooms)"};
static const char *const room_titles[] = {"Room",          "Type",   "Interior Size", "Interior Area",
                                          "Standard Area", "Living", "Conditioned"};
static int by_area(const void *a, const void *b) {
    Json *x = *(Json *const *)a, *y = *(Json *const *)b;
    double d = num(y, "standard") - num(x, "standard");
    return d < 0 ? -1 : d > 0 ? 1 : _stricmp(text(x, "name"), text(y, "name"));
}
static void summary_columns(HWND h) {
    const int floor_sizes[] = {15, 11, 10, 10, 14, 10, 13, 17}, room_sizes[] = {20, 16, 16, 13, 13, 10, 12};
    for (int k = 0; k < 2; k++) {
        int n = k ? COUNT(room_titles) : COUNT(floor_titles);
        const char *const *headers = k ? room_titles : floor_titles;
        const wchar_t *labels[8];
        wchar_t words[8][64];
        for (int j = 0; j < n; j++) {
            wide(words[j], COUNT(words[j]), headers[j]);
            labels[j] = words[j];
        }
        HWND grid = GetDlgItem(h, 10 + k);
        fit_report_columns(grid, labels, k ? room_sizes : floor_sizes, n);
        LVCOLUMNW fmt = {.mask = LVCF_FMT, .fmt = LVCFMT_RIGHT};
        for (int j = k ? 3 : 1; j < (k ? 5 : n); j++)
            ListView_SetColumn(grid, j, &fmt);
    }
}
static void summary_row(HWND grid, ReportText *out, const char *const *cells, int n) {
    if (out) {
        append_report_row(out, cells, n);
        return;
    }
    wchar_t words[8][512];
    const wchar_t *labels[8];
    for (int i = 0; i < n; i++) {
        wide(words[i], COUNT(words[i]), cells[i]);
        labels[i] = words[i];
    }
    report_row(grid, labels, n);
}
static void floor_summary_rows(AreaReport *d, HWND grid, ReportText *out) {
    static const char *const keys[] = {"living", "garage",      "porch",   "exterior",
                                       "other",  "conditioned", "interior"};
    if (out)
        append_report_row(out, floor_titles, COUNT(floor_titles));
    for (int i = 0; i <= count(d->floors); i++) {
        bool total = i == count(d->floors);
        Json *entry = total ? d->summary : at(d->floors, i);
        char values[7][64];
        const char *cells[8] = {total ? "Total" : text(entry, "name")};
        for (int j = 0; j < COUNT(keys); j++) {
            double area = num(entry, keys[j]);
            if (area > 0)
                format_area(values[j], area, units(plan()));
            cells[j + 1] = area > 0 ? values[j] : "";
        }
        summary_row(grid, out, cells, COUNT(cells));
    }
}
static void room_summary_rows(Json *floor0, HWND grid, ReportText *out) {
    Json *rooms = get(floor0, "rooms");
    if (out && count(rooms)) {
        const char *title[] = {text(floor0, "name")}, *blank[] = {""};
        append_report_row(out, blank, 1);
        append_report_row(out, title, 1);
        append_report_row(out, room_titles, COUNT(room_titles));
    }
    EACH (rooms, i) {
        Json *r = at(rooms, i);
        const char *type = text(r, "type");
        const char *name =
            !*type || SAME(type, "unspecified") ? "Unspecified" : type_name(app.lib, plan(), type);
        char interior[64], standard[64];
        format_area(interior, num(r, "interior"), units(plan()));
        format_area(standard, num(r, "standard"), units(plan()));
        const char *cells[] = {text(r, "name"),
                               name,
                               text(r, "dims"),
                               interior,
                               !out && is(r, "kind", "open-below") ? "" : standard,
                               num(r, "living") > 0 ? "Yes"
                               : out                ? "No"
                                                    : "",
                               num(r, "conditioned") > 0 ? "Yes"
                               : out                     ? "No"
                                                         : ""};
        summary_row(grid, out, cells, COUNT(cells));
        if (out && out->failed)
            break;
    }
}
static void show_floor_areas(HWND h, AreaReport *d, int i) {
    if (d->filling)
        return;
    d->filling = true;
    d->level = i;
    HWND grid = GetDlgItem(h, 11);
    SendMessageW(grid, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(grid);
    Json *floor0 = at(d->floors, i);
    int n = count(get(floor0, "rooms"));
    if (floor0) {
        wchar_t name[512], title[640];
        wide(name, COUNT(name), text(floor0, "name"));
        swprintf(title, COUNT(title), L"%ls   (%d room%ls)", name, n, n == 1 ? L"" : L"s");
        SetDlgItemTextW(h, 15, title);
        room_summary_rows(floor0, grid, NULL);
    } else
        SetDlgItemTextW(h, 15, L"Select a floor to see individual rooms.");
    if (n)
        ListView_SetItemState(grid, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    EnableWindow(GetDlgItem(h, IDOK), n > 0);
    SendMessageW(grid, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(grid, NULL, TRUE);
    d->filling = false;
}
static INT_PTR CALLBACK area_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    AreaReport *d = (AreaReport *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_X},
                                               {11, GROW_X | GROW_Y},
                                               {14, GROW_X},
                                               {15, GROW_X},
                                               {16, GROW_X | MOVE_Y},
                                               {12, MOVE_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (AreaReport *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        d->filling = true;
        for (int j = 10; j <= 11; j++)
            ListView_SetExtendedListViewStyle(GetDlgItem(h, j), LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER |
                                                                    LVS_EX_LABELTIP | LVS_EX_GRIDLINES);
        summary_columns(h);
        HWND list = GetDlgItem(h, 10);
        floor_summary_rows(d, list, NULL);
        ListView_SetItemState(list, app.level, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_EnsureVisible(list, app.level, FALSE);
        d->filling = false;
        show_floor_areas(h, d, app.level);
        SetFocus(list);
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            summary_columns(h);
        return TRUE;
    }
    HWND rooms = GetDlgItem(h, 11);
    if (msg == WM_NOTIFY && !d->filling) {
        NMHDR *header = (NMHDR *)lp;
        if (wp == 10 && header->code == LVN_ITEMCHANGED) {
            NMLISTVIEW *e = (NMLISTVIEW *)lp;
            if ((e->uNewState & LVIS_SELECTED) && !(e->uOldState & LVIS_SELECTED))
                show_floor_areas(h, d, e->iItem);
        } else if (wp == 11 && header->code == LVN_ITEMCHANGED)
            EnableWindow(GetDlgItem(h, IDOK), ListView_GetSelectedCount(rooms) > 0);
        else if (wp == 11 && (header->code == NM_RETURN ||
                              (header->code == NM_DBLCLK && ((NMITEMACTIVATE *)lp)->iItem >= 0)))
            SendMessageW(h, WM_COMMAND, IDOK, 0);
    }
    if (msg == WM_COMMAND) {
        switch (LOWORD(wp)) {
        case 12: {
            ReportText out = {0};
            floor_summary_rows(d, NULL, &out);
            EACH (d->floors, i)
                room_summary_rows(at(d->floors, i), NULL, &out);
            bool ok = out.data && copy_text(h, out.data);
            free(out.data);
            SetDlgItemTextW(
                h, 16, ok ? L"Copied the area summary for all floors." : L"Could not copy the area summary.");
            return TRUE;
        }
        case IDOK:
            d->choice =
                at(get(at(d->floors, d->level), "rooms"), ListView_GetNextItem(rooms, -1, LVNI_SELECTED));
            if (d->choice)
                EndDialog(h, IDOK);
            return TRUE;
        case IDCANCEL:
            EndDialog(h, IDCANCEL);
            return TRUE;
        }
    }
    return FALSE;
}
void show_area_summary(void) {
    Json *summary = room_summary(), *floors = get(summary, "floors");
    EACH (floors, i) {
        Json *rooms = get(at(floors, i), "rooms");
        if (count(rooms) > 1)
            qsort(rooms->child, (size_t)count(rooms), sizeof(Json *), by_area);
    }
    AreaReport d = {.summary = summary, .floors = floors};
    if (native_dialog(app.instance, MAKEINTRESOURCEW(235), app.main, area_dialog, (LPARAM)&d) == IDOK &&
        d.choice) {
        V q = pt(d.choice, "at");
        show_view(PLAN_VIEW);
        if (d.level != app.level)
            change_floor(d.level);
        int index = app.level == d.level ? room_at(&app.faces, q) : -1;
        if (index >= 0) {
            set_tool(SELECT_TOOL);
            remember_zoom();
            Bounds b = room_bounds(app.faces.room + index);
            app.center = mul(add(b.lo, b.hi), .5);
            app.zoom =
                clamp(.8 * fmin(app.width / fmax(1, b.hi.x - b.lo.x), app.height / fmax(1, b.hi.y - b.lo.y)),
                      .002, 80);
            select_one(room_at_point(q));
            redraw();
            update_ui();
        }
    }
    drop(summary);
}

static bool has_ceiling(Json *tag) {
    const char *kind = room_kind(app.lib, plan(), tag);
    return !is(get(tag, "ceiling"), "type", "none") && !SAME(kind, "attic") && !SAME(kind, "exterior");
}

static double ceiling_limit(const Room *room, Json *level) {
    Json *levels = get(plan(), "levels");
    for (int k = 1; k < count(levels); k++) {
        if (at(levels, k - 1) != level)
            continue;
        Json *above = at(levels, k);
        double top = num(above, "elevation") - num(level, "elevation") - num(above, "floorThickness"),
               limit = INFINITY;
        Faces upper = detect(plan(), id(above));
        for (int i = 0; i < upper.n; i++) {
            Room *r = &upper.room[i];
            if (!SAME(room_kind(app.lib, plan(), r->tag), "open-below") && overlaps_room(room, r->p, r->n))
                limit = fmin(limit, top + fmin(0, room_floor_offset(r->tag)));
        }
        free_faces(&upper);
        return limit;
    }
    return INFINITY;
}

typedef struct {
    Json *wall;
    double a, b;
} Plate;

static double round_height(double x) {
    return round(x * 1000) / 1000;
}
// Pivot about the high end until the whole stretch alongside this room clears the ceiling.
static void raise_rake(Plate *plate, double lo, double hi, double target) {
    double a = plate->a, b = plate->b, L = length(vec(plate->wall));
    if (L < .001)
        return;
    double s = clamp((b > a ? lo : hi) / L, 0, 1);
    if (a + (b - a) * s >= target - .001)
        return;
    if (target >= fmax(a, b) - .001)
        plate->a = plate->b = round_height(target);
    else if (b > a)
        plate->a = round_height((target - b * s) / (1 - s));
    else
        plate->b = round_height((target - a * (1 - s)) / s);
}
static bool adjust_ceiling_walls(Faces *faces, int index, Json *level, double height) {
    Room *room = faces->room + index;
    double fallback = number(level, "height", 96);
    double *prior = resize(NULL, sizeof(double) * (size_t)faces->n);
    for (int i = 0; i < faces->n; i++)
        prior[i] = i == index || !has_ceiling(faces->room[i].tag) ? 0 : ceiling_base(faces, i, fallback);
    Plate *plates = resize(NULL, sizeof(*plates) * (size_t)room->n);
    int n = 0;
    bool ok = true;
    Json *ops = get(plan(), "openings");
    for (int i = 0; i < room->n && ok; i++) {
        Json *w = faces->edge[room->edges[i] / 2].wall;
        if (is(w, "kind", "divider") || is(w, "kind", "railing") || is(w, "kind", "deck-railing"))
            continue;
        int k = 0;
        while (k < n && plates[k].wall != w)
            k++;
        if (k != n)
            continue;
        double a = num(w, "height"), b = number(w, "heightB", a);
        Plate *plate = plates + n++;
        *plate = (Plate){w, a, b};
        double h = height, lo = INFINITY, hi = 0;
        for (int j = 0; j < faces->edges; j++) {
            Stretch e = faces->edge[j];
            if (e.wall != w)
                continue;
            if (e.left == index || e.right == index) {
                double x = dist(pt(w, "a"), e.a), y = dist(pt(w, "a"), e.b);
                lo = fmin(lo, fmin(x, y));
                hi = fmax(hi, fmax(x, y));
            }
            if (e.left >= 0)
                h = fmax(h, prior[e.left]);
            if (e.right >= 0)
                h = fmax(h, prior[e.right]);
        }
        if (fabs(a - b) > .001)
            raise_rake(plate, lo, hi, height);
        else
            plate->a = plate->b = round_height(h);
        if (fabs(plate->a - a) < .0001 && fabs(plate->b - b) < .0001)
            continue;
        if (item_locked(w))
            ok = false;
        EACH (ops, j) {
            Json *o = at(ops, j);
            if (!is(o, "wallId", id(w)))
                continue;
            double x = num(o, "offset") + (plate->a < plate->b ? -1 : 1) * num(o, "width") / 2;
            double top = plate->a + (plate->b - plate->a) * clamp(x / fmax(.001, length(vec(w))), 0, 1);
            if (num(o, "sill") + num(o, "height") > top + .01)
                ok = false;
        }
    }
    if (ok) {
        for (int i = 0; i < n; i++) {
            Plate t = plates[i];
            if (item_locked(t.wall))
                continue;
            setnum(t.wall, "height", t.a);
            if (t.a != t.b)
                setnum(t.wall, "heightB", t.b);
            else
                unset(t.wall, "heightB");
        }
        for (int i = 0; i < faces->n; i++) {
            if (prior[i] <= 0 || get(get(faces->room[i].tag, "ceiling"), "height"))
                continue;
            if (fabs(ceiling_base(faces, i, fallback) - prior[i]) > .001) {
                Json *other = ensure_tag(faces->room + i, id(level)), *spec = ensure(other, "ceiling", OBJECT);
                if (!get(spec, "type"))
                    setstr(spec, "type", "flat");
                setnum(spec, "height", prior[i]);
            }
        }
    }
    free(plates);
    free(prior);
    return ok;
}

bool set_room_ceiling(Faces *faces, int index, const char *type, double height) {
    if (index < 0 || index >= faces->n || !isfinite(height) || height < 0 || height > 600 ||
        (height > 0 && height < 24))
        return false;
    Room *room = faces->room + index;
    if (!room->n || !room->edges)
        return false;
    Json *level = find_id(get(plan(), "levels"), text(faces->edge[room->edges[0] / 2].wall, "levelId"));
    Json *c = get(room->tag, "ceiling");
    const char *kind = room_kind(app.lib, plan(), room->tag);
    if (height && !SAME(*type ? type : text(c, "type"), "none") && !SAME(kind, "exterior") &&
        !SAME(kind, "attic")) {
        double cap = ceiling_limit(room, level);
        if (cap < 24)
            return false;
        if (height > cap) {
            height = cap;
            if (app.main && !visiting_specs())
                notice(L"The ceiling stops at the underside of the floor above.");
        }
        if (option(c, "adjustWalls", true) && !adjust_ceiling_walls(faces, index, level, height))
            return false;
    }
    c = ensure(ensure_tag(room, id(level)), "ceiling", OBJECT);
    if (*type)
        setstr(c, "type", type);
    if (height)
        setnum(c, "height", height);
    return true;
}
static const char *ceiling_types[] = {"flat", "vaulted", "cathedral", "tray", "coffered", "none"};
static bool ceiling_editable(Json *tag) {
    return !layer_locked(object_layer(plan(), tag, "rooms")) && !item_locked(tag);
}
static int ceiling_kind(Json *tag) {
    Json *spec = get(tag, "ceiling");
    for (int i = 0; i < COUNT(ceiling_types); i++)
        if (is(spec, "type", ceiling_types[i]))
            return FLAT_CEILING + i;
    return FLAT_CEILING;
}
// Return zero for an empty selection and -1 when the rooms have different ceilings.
int selected_ceiling(void) {
    int value = 0;
    for (int i = 0; i < selection_count(); i++) {
        Json *tag = selected_at(i);
        if (!get(tag, "at") || room_index(tag) < 0 || !ceiling_editable(tag))
            continue;
        int kind = ceiling_kind(tag);
        if (value && value != kind)
            return -1;
        value = kind;
    }
    return value;
}
bool can_delete_ceilings(void) {
    Json *planes = get(plan(), "ceilingPlanes");
    EACH (planes, i)
        if (!item_locked(at(planes, i)))
            return true;
    return false;
}
void ceiling_corners(Json *plane, V q[4]) {
    q[0] = pt(plane, "a");
    q[1] = pt(plane, "b");
    V depth = mul(unit(pt(plane, "up")), num(plane, "depth"));
    q[2] = add(q[1], depth);
    q[3] = add(q[0], depth);
}
static int rooms_under_plane(Json *plane, bool apply) {
    V q[4];
    ceiling_corners(plane, q);
    int n = 0;
    for (int i = 0; i < app.faces.n; i++) {
        Room *r = app.faces.room + i;
        if (!inside(r->label, q, 4) || !has_ceiling(r->tag) ||
            is(get(r->tag, "ceiling"), "type", "cathedral") || !ceiling_editable(r->tag))
            continue;
        if (apply) {
            Json *c = ensure(ensure_tag(r, level_id()), "ceiling", OBJECT);
            setstr(c, "type", "cathedral");
            unset(c, "followRoof");
        }
        n++;
    }
    return n;
}
typedef struct {
    Json *plane;
    double inside;
    char angle[64], ridge[64], rooms[96];
} CeilingEdit;
static void ceiling_edit_values(HWND h, Json *changes, void *context) {
    CeilingEdit *d = context;
    Json *o = copy(d->plane);
    merge_fields(o, changes);
    if (flag(changes, "reverse"))
        setpt(o, "up", mul(pt(o, "up"), -1));
    double height = number(changes, "_inside", d->inside), pitch = num(o, "pitch");
    snprintf(d->angle, sizeof d->angle, "%.1f degrees", atan(pitch / 12) * 180 / PI);
    plan_length(d->ridge, height + pitch * num(o, "depth") / 12, plan());
    int n = rooms_under_plane(o, false);
    snprintf(d->rooms, sizeof d->rooms, "%d room%s with a flat ceiling", n, n == 1 ? "" : "s");
    drop(o);
    refresh_inspector_field(h, "_angle");
    refresh_inspector_field(h, "_ridge");
    refresh_inspector_field(h, "_flat");
    enable_inspector_field(h, "_switch", n > 0);
}
static bool plane_settings(Json *plane) {
    double elev = num(floor_data(), "elevation"), h = elev + num(plane, "height");
    char baseline[64];
    CeilingEdit edit = {plane, h};
    plan_length(baseline, length(vec(plane)), plan());
    const Setting f[] = {{L"Plane", "pitch", L"Pitch", ROOF_PITCH, 6, 0, 24},
                         {L"Plane", "_angle", L"Angle", READ_FIELD, 0, 0, 0, edit.angle},
                         {L"Plane", "_inside", L"Height inside wall", DISTANCE, h, elev + 12, elev + 1200},
                         {L"Plane", "_ridge", L"Ridge height", READ_FIELD, 0, 0, 0, edit.ridge},
                         {L"Plane", "depth", L"Horizontal depth", POSITIVE, 120, 6, 1e7},
                         {L"Plane", "_baseline", L"Baseline length", READ_FIELD, 0, 0, 0, baseline},
                         {L"Plane", "reverse", L"Reverse direction", CHECK_BOX},
                         {L"Plane", "_flat", L"Rooms below", READ_FIELD, 0, 0, 0, edit.rooms},
                         {L"Plane", "_switch", L"Turn off flat ceilings below", CHECK_BOX}};
    Inspector ui = {L"Ceiling Plane Specification", plane, f, COUNT(f), .context = &edit,
                    .on_edit = ceiling_edit_values};
    if (!inspect_settings(&ui))
        return false;
    if (flag(plane, "reverse"))
        setpt(plane, "up", mul(pt(plane, "up"), -1));
    unset(plane, "reverse");
    if (get(plane, "_inside"))
        setnum(plane, "height", num(plane, "_inside") - elev);
    unset(plane, "_inside");
    if (flag(plane, "_switch"))
        rooms_under_plane(plane, true);
    unset(plane, "_switch");
    return true;
}

static const char *room_wall_material(const Room *room, int index) {
    const char *common = NULL;
    for (int j = 0; room->edges && j < room->n; j++) {
        Stretch edge = app.faces.edge[room->edges[j] / 2];
        if (is(edge.wall, "kind", "divider"))
            continue;
        const char *paint = room_paint(&app.faces, edge, edge.right == index);
        if (common && !SAME(common, paint))
            return "_mixed";
        common = paint;
    }
    return common ? common : "";
}
static Json *room_finishes(const Room *room, int index, Json *defaults) {
    Json *mats = material_list();
    setstr(list_row(mats, "Use default material", ""), "id", "");
    setstr(list_row(mats, "Multiple materials (no change)", ""), "id", "_mixed");
    const char *wall = room_wall_material(room, index);
    setstr(defaults, "_wallMaterial", wall);
    setstr(defaults, "_floorMaterial", surface_override(plan(), room->tag, "floor"));
    setstr(defaults, "_ceilingMaterial", surface_override(plan(), room->tag, "ceiling"));
    return mats;
}
static bool room_paint_changes(Json *edits, Room *room, int index) {
    Json *p = plan(), *mats = get(p, "materials"), *tag = room->tag;
    const char *keys[] = {"_floorMaterial", "_ceilingMaterial", "_wallMaterial"};
    const char *slots[] = {"floor", "ceiling"};
    for (int i = 0; i < COUNT(keys); i++) {
        if (!get(edits, keys[i]))
            continue;
        const char *choice = text(edits, keys[i]);
        if (!SAME(choice, "_mixed")) {
            if (*choice && !catalog_install(p, catalog_material(p, choice)))
                return false;
            if (i == 2) {
                for (int j = 0; room->edges && j < room->n; j++) {
                    Stretch edge = app.faces.edge[room->edges[j] / 2];
                    Json *w = edge.wall;
                    if (is(w, "kind", "divider") || item_locked(w))
                        continue;
                    char slot[128], key[768];
                    if (!face_slot(&app.faces, w, edge.left == index, index, slot))
                        return false;
                    if (snprintf(key, sizeof key, "%s:%s", id(w), slot) >= COUNT(key))
                        return false;
                    if (*choice)
                        setstr(mats, key, choice);
                    else
                        unset(mats, key);
                }
            } else {
                const char *slot = slots[i];
                char key[768];
                if (snprintf(key, sizeof key, "%s:%s", id(tag), slot) >= COUNT(key))
                    return false;
                if (!*choice) {
                    const char *type = text(tag, "type");
                    Json *base = profile(app.lib, p, type), *override = get(get(p, "roomTypeEdits"), type);
                    choice = text(get(override, slot) ? override : base, slot);
                    Json *applied = ensure(tag, "typeApplied", OBJECT);
                    setstr(applied, "type", *type ? type : "unspecified");
                    if (*choice)
                        setstr(applied, slot, choice);
                    else
                        unset(applied, slot);
                }
                if (*choice)
                    setstr(mats, key, choice);
                else
                    unset(mats, key);
            }
        }
        unset(edits, keys[i]);
    }
    return true;
}
static bool room_dimensions_edit(Json *temp, Json *tag, const Room *room, double height) {
    double base = num(floor_data(), "elevation");
    if (get(temp, "_floorElevation")) {
        setnum(ensure(temp, "structure", OBJECT), "floorOffset",
               round((num(temp, "_floorElevation") - base) * 1000) / 1000);
        unset(temp, "_floorElevation");
    }
    Json *st = get(temp, "structure");
    if (flag(temp, "_resetFinish"))
        unset(st, "floorFinish");
    double off = room_floor_offset(temp), floor_finish = number(st, "floorFinish", .75);
    Json *c = get(temp, "ceiling");
    if (flag(temp, "_resetCeilingFinish"))
        unset(c, "finish");
    else if (get(temp, "_resetCeilingFinish") && !get(c, "finish")) {
        c = ensure(temp, "ceiling", OBJECT);
        setnum(c, "finish", .5);
    }
    double h = number(c, "height", height), finish = number(c, "finish", .5);
    if (get(temp, "_ceilingElevation"))
        h = num(temp, "_ceilingElevation") - base;
    if (get(temp, "_rough"))
        h = num(temp, "_rough") + off - floor_finish;
    if (get(temp, "_finished"))
        h = num(temp, "_finished") + off + finish;
    if (get(temp, "_flat")) {
        c = ensure(temp, "ceiling", OBJECT);
        setstr(c, "type", flag(temp, "_flat") ? "flat" : "cathedral");
        if (!flag(temp, "_flat"))
            setbool(c, "followRoof", true);
    }
    if (get(temp, "_ceilingElevation") || get(temp, "_rough") || get(temp, "_finished") ||
        (get(temp, "followHeight") && !flag(temp, "followHeight"))) {
        if (h < 24 || h > 600)
            return false;
        setnum(ensure(temp, "ceiling", OBJECT), "height", h);
    }
    const char *fields[] = {"_rough", "_finished", "_ceilingElevation", "_flat"};
    for (int i = 0; i < COUNT(fields); i++)
        unset(temp, fields[i]);
    Json *spec = get(temp, "labelSpec"), *old = get(tag, "labelSpec");
    if (flag(spec, "absolute") != flag(old, "absolute")) {
        V pos = xy(spec);
        if (num(spec, "x") == num(old, "x"))
            pos.x += flag(spec, "absolute") ? room->label.x : -room->label.x;
        if (num(spec, "y") == num(old, "y"))
            pos.y += flag(spec, "absolute") ? room->label.y : -room->label.y;
        setxy(spec, pos);
    }
    return true;
}

static bool room_finish_edit(Json *temp, Json *tag) {
    const char *old = *text(tag, "type") ? text(tag, "type") : "unspecified";
    if (!is(temp, "type", old) || is(temp, "_roomMoldings", "default"))
        reset_type_moldings(temp);
    if (is(temp, "_roomMoldings", "edit")) {
        Json *items = room_moldings(app.lib, plan(), temp);
        if (!edit_molding_list(items, false)) {
            drop(items);
            return false;
        }
        put(temp, "moldingList", items);
        unset(temp, "moldings");
    }
    if (is(temp, "_roomCovers", "edit")) {
        Json *items = get(temp, "wallCoverings");
        if (!items || items->kind != ARRAY)
            items = put(temp, "wallCoverings", node(ARRAY));
        if (!edit_molding_list(items, true))
            return false;
    } else if (is(temp, "_roomCovers", "none"))
        unset(temp, "wallCoverings");
    return true;
}
static void apply_room_label(Json *t, Json *temp) {
    Json *options = get(temp, "labelOptions"), *spec = get(temp, "labelSpec"), *old = get(t, "labelSpec");
    if (flag(temp, "_labelPosition")) {
        const char *keys[] = {"x", "y", "angle", "absolute"};
        for (int i = 0; i < COUNT(keys); i++) {
            unset(spec, keys[i]);
            unset(old, keys[i]);
        }
    }
    if (flag(temp, "_labelSize")) {
        unset(spec, "size");
        unset(old, "size");
    }
    if (flag(temp, "_labelParts")) {
        unset(temp, "labelOptions");
        unset(t, "labelOptions");
    } else if (options) {
        Json *type = get(get(plan(), "roomTypeEdits"), text(temp, "type")),
             *defaults = get(settings(plan()), "roomLabels");
        const char *parts[] = {"name", "area", "dims", "show"};
        for (int i = 0; i < COUNT(parts); i++) {
            const char *key = parts[i];
            bool def = i == 3 || show_part(NULL, type, defaults, key);
            if (get(options, key) && flag(options, key) == def &&
                (!get(get(t, "labelOptions"), key) || flag(get(t, "labelOptions"), key) != def)) {
                unset(options, key);
                unset(get(t, "labelOptions"), key);
            }
        }
    }
    unset(temp, "_labelSize");
    unset(temp, "_labelPosition");
    unset(temp, "_labelParts");
}

static void type_editor(HWND owner, Json *model, const char *initial, char *choice);
typedef struct {
    Json *types, *model, *temp;
    bool full_height;
    char living[160], conditioned[160];
    PlatformEdit platform;
} RoomOptions;
static void area_choices(RoomOptions *o, Json *t) {
    snprintf(o->living, sizeof o->living,
             "default=Room type default (%s)|yes=Include in living area|no=Exclude from living area",
             o->full_height && flag(t, "living") ? "included" : "excluded");
    snprintf(o->conditioned, sizeof o->conditioned,
             "default=Room type default (%s)|yes=Conditioned|no=Unconditioned",
             flag(t, "conditioned") ? "conditioned" : "unconditioned");
}
static const char *area_rule(Json *t, const char *key) {
    return !get(t, key) ? "default" : flag(t, key) ? "yes" : "no";
}
static void apply_area_rule(Json *temp, Json *tag, const char *rule, const char *key) {
    if (is(temp, rule, "default")) {
        unset(temp, key);
        unset(tag, key);
    } else if (get(temp, rule))
        setbool(temp, key, is(temp, rule, "yes"));
    unset(temp, rule);
}
static void room_options(HWND h, Json *edits, void *context) {
    RoomOptions *o = context;
    platform_changed(h, edits, &o->platform);
    const char *type = text(get(edits, "type") ? edits : o->temp, "type");
    bool manage = flag(edits, "_types");
    if (manage) {
        unset(edits, "_types");
        if (!o->model) {
            // Only copy the plan fields touched by the nested Room Types dialog.
            o->model = node(OBJECT);
            const char *keys[] = {"settings",  "roomTypeEdits",   "roomTags",
                                  "materials", "customMaterials", "textures"};
            for (int i = 0; i < COUNT(keys); i++)
                if (get(plan(), keys[i]))
                    put(o->model, keys[i], copy(get(plan(), keys[i])));
        }
        char choice[512] = {0};
        type_editor(h, o->model, type, choice);
        Json *fresh = plan_room_types(o->model);
        Json old = *o->types;
        *o->types = *fresh;
        *fresh = old;
        drop(fresh);
        if (*choice || !find_id(o->types, type)) {
            setstr(edits, "type", *choice ? choice : "unspecified");
            type = text(edits, "type");
        }
        refresh_inspector_field(h, "type");
    }
    if (manage || get(edits, "type")) {
        area_choices(o, find_id(o->types, type));
        refresh_inspector_field(h, "_living");
        refresh_inspector_field(h, "_conditioned");
    }
}
static void adopt_room_types(Json *draft) {
    if (!draft)
        return;
    const char *keys[] = {"roomTypeEdits", "materials", "customMaterials", "textures"};
    for (int i = 0; i < COUNT(keys); i++) {
        const char *key = keys[i];
        Json *value = get(draft, key);
        if (json_stamp(0, value) == json_stamp(0, get(plan(), key)))
            continue;
        if (value)
            put(plan(), key, copy(value));
        else
            unset(plan(), key);
    }
    // Preserve tag pointers held by the room graph and current selection.
    Json *live = get(plan(), "roomTags"), *tags = get(draft, "roomTags");
    EACH (tags, i) {
        Json *dst = at(live, i), *src = at(tags, i);
        if (dst && is(src, "id", id(dst)) && json_stamp(0, dst) != json_stamp(0, src)) {
            const char *keys0[] = {"type", "moldingList", "moldings", "typeApplied"};
            for (int k = 0; k < COUNT(keys0); k++) {
                const char *key = keys0[k];
                if (get(src, key))
                    put(dst, key, copy(get(src, key)));
                else
                    unset(dst, key);
            }
        }
    }
}
bool room_specification(Json *tag, int index) {
    if (tag && find_id(get(plan(), "ceilingPlanes"), id(tag)) == tag) {
        if (plane_settings(tag))
            changed(true);
        return true;
    }
    if (index < 0)
        index = room_index(tag);
    if (automatic_room(tag))
        tag = NULL;
    if (index < 0 || index >= app.faces.n || (tag && app.faces.room[index].tag != tag))
        return false;
    Room *room = app.faces.room + index;
    if (!tag)
        tag = room->tag;
    Json *temp = tag ? copy(tag) : node(OBJECT), *types = room_types();
    if (!get(temp, "type"))
        setstr(temp, "type", "unspecified");
    double h = ceiling_base(&app.faces, index, num(floor_data(), "height"));
    double elev = num(floor_data(), "elevation"), off = room_floor_offset(tag);
    double floor_finish = number(get(tag, "structure"), "floorFinish", .75);
    Json *ceil0 = get(tag, "ceiling"), *defaults = node(OBJECT);
    Json *mats = room_finishes(room, index, defaults);
    Json *label_type = get(get(plan(), "roomTypeEdits"), text(temp, "type")),
         *label_defaults = get(settings(plan()), "roomLabels");
    char area[64], perimeter[64], size[160], above[64] = "None", below[64] = "None";
    double length0 = 0;
    for (int i = 0; i < room->n; i++)
        length0 += dist(room->p[i], room->p[(i + 1) % room->n]);
    format_area(area, room->area, units(plan()));
    format_room_size(size, room_dimensions(room), units(plan()));
    plan_length(perimeter, length0, plan());
    Json *levels = get(plan(), "levels");
    if (app.level > 0)
        plan_length(below, num(at(levels, app.level - 1), "elevation"), plan());
    if (app.level + 1 < count(levels))
        plan_length(above, num(at(levels, app.level + 1), "elevation"), plan());
    RoomOptions options = {.types = types,
                           .temp = temp,
                           .full_height =
                               room_wall_height(&app.faces, index, num(floor_data(), "height")) >= 48};
    area_choices(&options, find_id(types, text(temp, "type")));
    setstr(defaults, "_living", area_rule(tag, "livingArea"));
    setstr(defaults, "_conditioned", area_rule(tag, "conditioned"));
    const Setting fields[] = {
        {L"Room", "type", L"Room type", CHOICE, 0, 0, 0, NULL, types},
        {L"Room", "name", L"Name (blank uses type)", LABEL},
        {L"Room", "_living", L"Living area", CHOICE, 0, 0, 0, options.living},
        {L"Room", "_conditioned", L"Conditioned space", CHOICE, 0, 0, 0, options.conditioned},
        {L"Room", "roofOver", L"Roof over this room", CHECK_BOX,
         !SAME(room_kind(app.lib, plan(), tag), "exterior")},
        {L"Room", "_size", L"Interior dimensions", READ_FIELD, 0, 0, 0, size},
        {L"Room", "_area", L"Interior area", READ_FIELD, 0, 0, 0, area},
        {L"Room", "_perimeter", L"Perimeter", READ_FIELD, 0, 0, 0, perimeter},
        {L"Room", "_types", L"Room types", ACTION_FIELD, 0, 0, 0, "Define Room Types..."},
        {L"Structure", "_above", L"Floor above", READ_FIELD, 0, 0, 0, above},
        {L"Structure", "_ceilingElevation", L"Ceiling elevation", DISTANCE, elev + h, elev + 24, elev + 600},
        {L"Structure", "_floorElevation", L"Floor elevation", DISTANCE, elev + off, elev - 120, elev + 120},
        {L"Structure", "_below", L"Floor below", READ_FIELD, 0, 0, 0, below},
        {L"Structure", "_rough", L"Rough ceiling (R)", DISTANCE, h - off + floor_finish, 24, 600},
        {L"Structure", "_finished", L"Finished ceiling (F)", DISTANCE, h - number(ceil0, "finish", .5) - off,
         24, 600},
        {L"Structure", "structure.floorOffset", L"Relative floor height", DISTANCE, off, -120, 120},
        {L"Structure", "structure.floorFinish", L"Floor finish thickness", DISTANCE, .75, 0, 12},
        {L"Structure", "_resetFinish", L"Use default finish thickness", CHECK_BOX,
         !get(get(tag, "structure"), "floorFinish")},
        {L"Materials", "_floorMaterial", L"Floor", CHOICE, 0, 0, 0, NULL, mats},
        {L"Materials", "_wallMaterial", L"Walls facing this room", CHOICE, 0, 0, 0, NULL, mats},
        {L"Materials", "_ceilingMaterial", L"Ceiling", CHOICE, 0, 0, 0, NULL, mats},
        {L"Materials", "_fillMode", L"Plan fill", CHOICE,
         !get(tag, "fill")    ? 0
         : *text(tag, "fill") ? 2
                              : 1,
         0, 0, "auto=Room type default|none=No fill|color=Solid color"},
        {L"Materials", "fill", L"Fill color (#RRGGBB)", HEX_COLOR},
        {L"Ceiling", "ceiling.type", L"Type", CHOICE, 0, 0, 0,
         "flat=Flat|vaulted=Vaulted (shed)|cathedral=Cathedral|tray=Tray|coffered=Coffered|none=No ceiling"},
        {L"Ceiling", "ceiling.height", L"Height above level", POSITIVE, h, 24, 600},
        {L"Ceiling", "ceiling.finish", L"Finish thickness", DISTANCE, .5, 0, 48},
        {L"Ceiling", "_resetCeilingFinish", L"Use default ceiling finish", CHECK_BOX, !get(ceil0, "finish")},
        {L"Ceiling", "ceiling.adjustWalls", L"Move walls with ceiling", CHECK_BOX, 1},
        {L"Ceiling", "ceiling.pitch", L"Pitch", ROOF_PITCH, 6, 0, 24},
        {L"Ceiling", "ceiling.direction", L"Ridge or low side", CHOICE, 0, 0, 0,
         "auto=Automatic|x=Horizontal|y=Vertical"},
        {L"Ceiling", "ceiling.flip", L"Reverse slope", CHECK_BOX},
        {L"Ceiling", "ceiling.followRoof", L"Follow roof above", CHECK_BOX, 1},
        {L"Ceiling", "followHeight", L"Height from walls", CHECK_BOX, !get(ceil0, "height")},
        {L"Ceiling", "_flat", L"Flat ceiling over this room", CHECK_BOX,
         !is(ceil0, "type", "vaulted") && !is(ceil0, "type", "cathedral") && !is(ceil0, "type", "none")},
        {L"Tray and coffers", "ceiling.trayInset", L"Tray inset", POSITIVE, 18, 1, 240},
        {L"Tray and coffers", "ceiling.trayRise", L"Tray rise", POSITIVE, 12, 1, 72},
        {L"Tray and coffers", "ceiling.traySides", L"Tray sides", CHOICE, 0, 0, 0,
         "vertical=Vertical|sloped=Sloped"},
        {L"Tray and coffers", "ceiling.trayRecess", L"Raise center", CHECK_BOX, 1},
        {L"Tray and coffers", "ceiling.trayCrown", L"Crown molding", CHECK_BOX},
        {L"Tray and coffers", "ceiling.cofferSpacing", L"Coffer spacing", POSITIVE, 48, 12, 240},
        {L"Tray and coffers", "ceiling.beamWidth", L"Beam width", POSITIVE, 6, 1, 24},
        {L"Tray and coffers", "ceiling.beamDepth", L"Beam depth", POSITIVE, 6, 1, 36},
        {L"Framing", "_retainFloor", L"Retain floor framing", CHECK_BOX,
         frame_retained(plan(), FRAME_FLOOR, floor_data())},
        {L"Framing", "_retainCeiling", L"Retain ceiling framing", CHECK_BOX,
         frame_retained(plan(), FRAME_CEILING, floor_data())},
        {L"Framing", "_scope", L"Applies to", READ_FIELD, 0, 0, 0, "The entire platform on this floor"},
        {L"Moldings", "_roomMoldings", L"Moldings", CHOICE, 0, 0, 0,
         "keep=No change|default=Use room type defaults|edit=Edit individual moldings..."},
        {L"Moldings", "_roomCovers", L"Wall coverings", CHOICE, 0, 0, 0,
         "keep=No change|none=None|edit=Edit wall coverings..."},
        {L"Label", "labelOptions.show", L"Show label", CHECK_BOX, 1},
        {L"Label", "labelOptions.name", L"Show name", CHECK_BOX,
         show_part(NULL, label_type, label_defaults, "name")},
        {L"Label", "labelOptions.dims", L"Show dimensions", CHECK_BOX,
         show_part(NULL, label_type, label_defaults, "dims")},
        {L"Label", "labelOptions.area", L"Show area", CHECK_BOX,
         show_part(NULL, label_type, label_defaults, "area")},
        {L"Label", "labelSpec.text", L"Custom label", LABEL},
        {L"Label", "labelSpec.size", L"Name text height", POSITIVE,
         number(get(settings(plan()), "roomLabels"), "size", 9), .1, 120},
        {L"Label", "labelSpec.angle", L"Clockwise angle", REAL_VALUE, 0, -360, 360},
        {L"Label", "labelSpec.absolute", L"Absolute position", CHECK_BOX},
        {L"Label", "labelSpec.x", L"Horizontal position", DISTANCE, 0, -1e7, 1e7},
        {L"Label", "labelSpec.y", L"Vertical position", DISTANCE, 0, -1e7, 1e7},
        {L"Label", "labelSpec.border", L"Display border", CHECK_BOX},
        {L"Label", "labelSpec.fill", L"Background (#RRGGBB)", HEX_COLOR},
        {L"Label", "_labelParts", L"Use default label content", CHECK_BOX},
        {L"Label", "_labelSize", L"Use default text height", CHECK_BOX},
        {L"Label", "_labelPosition", L"Center label automatically", CHECK_BOX}};
    Setting combined[COUNT(fields) + 32];
    memcpy(combined, fields, sizeof(fields));
    int n = COUNT(fields);
    if (is_platform(plan(), tag)) {
        Deck d = visiting_specs() ? walking_deck(plan(), tag, &app.faces, index)
                                  : deck_layout(plan(), tag, &app.faces, index);
        n += platform_settings(combined + n, COUNT(combined) - n, &options.platform, defaults, &d);
        free_deck(&d);
    }
    Inspector ui = {L"Room Specification",  temp, combined, n, NULL, NULL, defaults, .context = &options,
                    .on_edit = room_options};
    if (inspect_settings(&ui) && room_finish_edit(temp, tag)) {
        adopt_room_types(options.model);
        bool ok = room_dimensions_edit(temp, tag, room, h);
        const char *retain[] = {"_retainFloor", "_retainCeiling"};
        for (int i = 0; i < COUNT(retain); i++) {
            int group = i ? FRAME_CEILING : FRAME_FLOOR;
            if (get(temp, retain[i]) && flag(temp, retain[i]) != frame_retained(plan(), group, floor_data()))
                ok &= retain_frame(plan(), group, floor_data(), flag(temp, retain[i]));
            unset(temp, retain[i]);
        }
        Json *next = get(temp, "ceiling");
        bool adjust = get(next, "height") &&
                      (num(next, "height") != num(ceil0, "height") ||
                       (!option(ceil0, "adjustWalls", true) && option(next, "adjustWalls", true)) ||
                       (is(ceil0, "type", "none") && !is(next, "type", "none")));
        bool reset = flag(temp, "followHeight");
        unset(temp, "followHeight");
        Json *t = ensure_tag(room, level_id());
        apply_area_rule(temp, t, "_living", "livingArea");
        apply_area_rule(temp, t, "_conditioned", "conditioned");
        if (flag(temp, "_resetCeilingFinish"))
            unset(get(t, "ceiling"), "finish");
        unset(temp, "_resetCeilingFinish");
        finish_platform_settings(&options.platform, get(t, "deck"), temp);
        bool different = !is(temp, "type", *text(t, "type") ? text(t, "type") : "unspecified");
        if (different) {
            if (is(temp, "name", text(t, "name")) &&
                (is(t, "name", "Room") || is(t, "name", type_name(app.lib, plan(), text(t, "type")))))
                unset(temp, "name");
            if (!is(temp, "type", "unspecified") &&
                option(get(temp, "labelOptions"), "show", true) == option(get(t, "labelOptions"), "show", true))
                unset(get(temp, "labelOptions"), "show");
            assign_room_type(t, text(temp, "type"));
        }
        if (is(temp, "_roomMoldings", "default") || is(temp, "_roomMoldings", "edit"))
            reset_type_moldings(t);
        if (is(temp, "_roomCovers", "none") ||
            (is(temp, "_roomCovers", "edit") && !count(get(temp, "wallCoverings")))) {
            unset(t, "wallCoverings");
            unset(temp, "wallCoverings");
        }
        unset(temp, "_roomMoldings");
        unset(temp, "_roomCovers");
        apply_room_label(t, temp);
        if (is(temp, "_fillMode", "auto")) {
            unset(t, "fill");
            unset(temp, "fill");
        } else if (is(temp, "_fillMode", "none"))
            setstr(temp, "fill", "");
        else if (is(temp, "_fillMode", "color") && !*text(temp, "fill"))
            setstr(temp, "fill", "#FBFAF7");
        unset(temp, "_fillMode");
        if (flag(temp, "_resetFinish"))
            unset(get(t, "structure"), "floorFinish");
        else if (get(temp, "_resetFinish") && !property(temp, "structure.floorFinish"))
            setnum(ensure(temp, "structure", OBJECT), "floorFinish", floor_finish);
        unset(temp, "_resetFinish");
        ok = ok && room_paint_changes(temp, room, index);
        unset(temp, "typeApplied");
        unset(temp, "id");
        unset(temp, "levelId");
        merge_fields(t, temp);
        if (flag(t, "roofOver") == !SAME(room_kind(app.lib, plan(), t), "exterior"))
            unset(t, "roofOver");
        Json *ceiling = get(t, "ceiling");
        if (reset)
            unset(ceiling, "height");
        else if (ok && adjust)
            ok = set_room_ceiling(&app.faces, index, text(ceiling, "type"), num(ceiling, "height"));
        select_one(t);
        changed(ok);
    }
    drop(options.model);
    drop(defaults);
    drop(mats);
    drop(types);
    drop(temp);
    return true;
}
static void change_label_parts(Json *dst, Json *values) {
    Json *defaults = get(settings(plan()), "roomLabels");
    const char *keys[] = {"name", "dims", "area"};
    for (int i = 0; i < COUNT(keys); i++) {
        const char *key = keys[i];
        if (!get(values, key))
            continue;
        if (flag(values, key) == option(defaults, key, true))
            unset(get(dst, "labelParts"), key);
        else
            setbool(ensure(dst, "labelParts", OBJECT), key, flag(values, key));
    }
    if (!count(get(dst, "labelParts")))
        unset(dst, "labelParts");
}
static void copy_type(Json *e, Json *t) {
    setstr(e, "from", *text(t, "from") ? text(t, "from") : id(t));
    const char *keys[] = {"label", "fn", "living", "conditioned", "fill", "moldings", "labelParts"};
    for (int i = 0; i < COUNT(keys); i++)
        if (get(t, keys[i]))
            put(e, keys[i], copy(get(t, keys[i])));
    const char *slots[] = {"floor", "ceiling"};
    for (int i = 0; i < COUNT(slots); i++) {
        const char *key = slots[i];
        put(e, key, get(t, key) ? copy(get(t, key)) : node(NIL));
    }
    setnum(e, "order", number(t, "order", 500) + .5);
}
static bool edit_room_types(Json *p, Json *types, Json *changes, bool duplicate) {
    Json *edits = get(p, "roomTypeEdits"), *tags = get(p, "roomTags");
    if (flag(changes, "_restoreDeleted")) {
        bool any = false;
        for (int i = count(edits) - 1; i >= 0; i--) {
            Json *e = at(edits, i);
            if (!flag(e, "deleted"))
                continue;
            unset(e, "deleted");
            if (!count(e))
                remove_at(edits, i);
            any = true;
        }
        if (!count(edits))
            unset(p, "roomTypeEdits");
        return any;
    }
    bool new_type = !count(types) || duplicate;
    if (!count(changes) || (new_type && !*text(changes, "label")) || (duplicate && count(types) != 1))
        return false;
    const char *slots[] = {"floor", "ceiling"};
    for (int i = 0; i < COUNT(slots); i++) {
        const char *name = text(changes, slots[i]);
        if (*name && !catalog_install(p, catalog_material(p, name)))
            return false;
    }
    edits = ensure(p, "roomTypeEdits", OBJECT);
    bool any = false;
    for (int j = 0; j < (new_type ? 1 : count(types)); j++) {
        Json *t = at(types, j);
        char custom[64];
        const char *key = id(t);
        if (new_type) {
            int serial = 1;
            do {
                snprintf(custom, sizeof custom, "room-type-%d", serial++);
            } while (get(edits, custom));
            key = custom;
        }
        bool fixed = SAME(key, "unspecified");
        if (flag(changes, "_delete")) {
            if (new_type || fixed)
                continue;
            if (flag(t, "custom"))
                unset(edits, key);
            else
                setbool(ensure(edits, key, OBJECT), "deleted", true);
            EACH (tags, k) {
                Json *tag = at(tags, k);
                if (!is(tag, "type", key))
                    continue;
                unset(tag, "type");
                reset_type_moldings(tag);
                sync_type(p, tag, "unspecified");
            }
            any = true;
            continue;
        }
        if (flag(changes, "_restore") && !new_type) {
            if (!get(edits, key)) {
                any = true;
                continue;
            }
            if (flag(t, "custom")) {
                Json *e = put(edits, key, node(OBJECT));
                setstr(e, "label", text(t, "label"));
                if (*text(t, "from"))
                    setstr(e, "from", text(t, "from"));
                if (get(t, "order"))
                    setnum(e, "order", num(t, "order"));
            } else
                unset(edits, key);
        } else {
            Json *e = ensure(edits, key, OBJECT);
            if (duplicate)
                copy_type(e, t);
            if (!fixed && *text(changes, "label") && count(types) <= 1)
                setstr(e, "label", text(changes, "label"));
            if (!fixed && *text(changes, "fn") && !is(t, "fn", text(changes, "fn"))) {
                setstr(e, "fn", text(changes, "fn"));
                unset(e, "living");
                unset(e, "conditioned");
            }
            const char *keys[] = {"living", "conditioned", "moldings"};
            for (int i = 0; i < COUNT(keys); i++)
                if (get(changes, keys[i]))
                    put(e, keys[i], copy(get(changes, keys[i])));
            for (int i = 0; i < COUNT(slots); i++) {
                const char *slot = slots[i];
                if (get(changes, slot))
                    put(e, slot, *text(changes, slot) ? copy(get(changes, slot)) : node(NIL));
            }
            if (is(changes, "_fillMode", "auto"))
                unset(e, "fill");
            else if (is(changes, "_fillMode", "none"))
                setstr(e, "fill", "");
            else if (*text(changes, "fill"))
                setstr(e, "fill", text(changes, "fill"));
            else if (is(changes, "_fillMode", "color") && !*text(e, "fill"))
                setstr(e, "fill", "#E9DFC9");
            if (is(changes, "_moldingMode", "floor"))
                unset(e, "moldings");
            if (is(changes, "_moldingMode", "freeze")) {
                Json *room = node(OBJECT);
                setstr(room, "type", key);
                put(e, "moldings", room_moldings(app.lib, p, room));
                drop(room);
            }
            change_label_parts(e, get(changes, "labelParts"));
            if (!count(e))
                unset(edits, key);
        }
        EACH (tags, k) {
            Json *tag = at(tags, k);
            if (is(tag, "type", key) || (fixed && !*text(tag, "type")))
                sync_type(p, tag, key);
        }
        any = true;
    }
    if (!count(edits))
        unset(p, "roomTypeEdits");
    return any;
}
bool change_room_types(Json *types, Json *changes, bool duplicate) {
    return edit_room_types(plan(), types, changes, duplicate);
}
static Json *type_form(Json *t) {
    Json *form = t ? copy(t) : node(OBJECT);
    if (!t) {
        setstr(form, "label", "New Room Type");
        setstr(form, "fn", "interior");
    }
    const char *slots[] = {"floor", "ceiling"};
    for (int i = 0; i < COUNT(slots); i++)
        if (!*text(form, slots[i]))
            setstr(form, slots[i], "");
    setstr(form, "_fillMode", !get(form, "fill") ? "auto" : *text(form, "fill") ? "color" : "none");
    setstr(form, "_moldingMode", "keep");
    Json *parts = ensure(form, "labelParts", OBJECT), *labels = get(settings(plan()), "roomLabels");
    const char *keys[] = {"name", "dims", "area"};
    for (int i = 0; i < COUNT(keys); i++)
        if (!get(parts, keys[i]))
            setbool(parts, keys[i], option(labels, keys[i], true));
    return form;
}
#define ROOM_FUNCTIONS                                                                                         \
    "interior=Interior|garage=Garage|porch=Porch|slab=Slab|deck=Deck|balcony=Balcony|court=Court|attic=Attic|" \
    "open-below=Open below"
static const wchar_t type_help[] = L"A room type sets the function, area calculations, moldings, plan fill, "
                                   L"labels and finishes for rooms of that type. "
                                   L"Rooms that use the default finish follow changes here. Finishes painted "
                                   L"on individual rooms stay in place.";
static Json *type_fields(HWND owner, Json *model, Json *types, bool duplicate, bool rename_only) {
    Json *t = at(types, 0), *mats = material_list(), *values = node(OBJECT), *form = type_form(t);
    bool many = count(types) > 1, fixed = t && !duplicate && !many && SAME(id(t), "unspecified");
    setstr(list_row(mats, "Use default material", ""), "id", "");
    if (duplicate) {
        char name[512];
        snprintf(name, sizeof name, "%s 2", text(t, "label"));
        setstr(form, "label", name);
    }
    Setting fields[] = {{L"Type", "label", L"Type name", LABEL},
                        {L"Type", "fn", L"Function", CHOICE, 0, 0, 0, ROOM_FUNCTIONS},
                        {L"Type", "living", L"Include in living area", CHECK_BOX, 1},
                        {L"Type", "conditioned", L"Conditioned", CHECK_BOX, 1},
                        {L"Type", "_areaNote", L"After changing function", READ_FIELD, 0, 0, 0,
                         "Area follows the new function unless changed here."},
                        {L"Finishes", "floor", L"Floor material", CHOICE, 0, 0, 0, NULL, mats},
                        {L"Finishes", "ceiling", L"Ceiling material", CHOICE, 0, 0, 0, NULL, mats},
                        {L"Finishes", "_moldingMode", L"Moldings", CHOICE, 0, 0, 0,
                         many ? "keep=No change|floor=Use floor defaults|freeze=Keep current profiles"
                              : "keep=No change|floor=Use floor defaults|edit=Edit individual moldings..."},
                        {L"Finishes", "_fillMode", L"Plan fill", CHOICE, 0, 0, 0,
                         "auto=Default tint|none=No fill|color=Solid color"},
                        {L"Finishes", "fill", L"Fill color (#RRGGBB)", HEX_COLOR},
                        {L"Label", "labelParts.name", L"Show name", CHECK_BOX, 1},
                        {L"Label", "labelParts.dims", L"Show dimensions", CHECK_BOX, 1},
                        {L"Label", "labelParts.area", L"Show area", CHECK_BOX, 1},
                        {L"Defaults", "_restore", L"Reset to original defaults", CHECK_BOX}};
    int start = fixed ? 2 : many ? 1 : 0;
    int end = rename_only ? 1 : COUNT(fields) - (!t || duplicate);
    Json *mixed = many ? node(OBJECT) : NULL;
    for (int i = 1; i < count(types); i++) {
        Json *b = type_form(at(types, i));
        for (int j = start; j < end; j++) {
            const char *key = fields[j].path;
            if (json_stamp(0, property(form, key)) != json_stamp(0, property(b, key)))
                setbool(mixed, key, true);
        }
        drop(b);
    }
    Inspector ui = {rename_only ? L"Rename Room Type"
                    : many      ? L"Multiple Room Type Defaults"
                                : L"Room Type",
                    values,
                    fields + start,
                    end - start,
                    owner,
                    NULL,
                    form,
                    mixed,
                    .help = type_help};
    bool ok = inspect_settings(&ui);
    if (many) {
        Json *nested = node(OBJECT);
        EACH (values, i)
            assign_property(nested, at(values, i)->key, copy(at(values, i)));
        drop(values);
        values = nested;
    }
    if (ok && (!t || duplicate) && !get(values, "label"))
        setstr(values, "label", text(form, "label"));
    if (ok && get(values, "label") && !*text(values, "label")) {
        native_prompt(owner, L"Enter a name for this room type.", L"Room Type", MB_ICONINFORMATION);
        ok = false;
    }
    if (ok && !flag(values, "_restore") && is(values, "_moldingMode", "edit")) {
        Json *tag = node(OBJECT);
        setstr(tag, "type", id(t));
        Json *list = room_moldings(app.lib, model, tag);
        drop(tag);
        ok = edit_molding_list(list, false);
        if (ok)
            put(values, "moldings", list);
        else
            drop(list);
    }
    drop(mats);
    drop(mixed);
    drop(form);
    if (ok && count(values))
        return values;
    drop(values);
    return NULL;
}

typedef struct {
    DialogLayout layout;
    Json *model, *types;
    const char *initial;
    char choice[512];
    bool filling;
} RoomTypePanel;
static void type_table(HWND list) {
    const wchar_t *columns[] = {L"Name", L"Function", L"Living", L"Conditioned", L"Source"};
    const int widths[] = {31, 22, 12, 19, 16};
    fit_report_columns(list, columns, widths, COUNT(columns));
}
static void update_type_list(HWND h, RoomTypePanel *d) {
    if (d->filling)
        return;
    HWND list = GetDlgItem(h, 10);
    int n = (int)ListView_GetSelectedCount(list);
    Json *first = at(d->types, ListView_GetNextItem(list, -1, LVNI_SELECTED));
    bool can = n > 1 || (first && !is(first, "id", "unspecified"));
    EnableWindow(GetDlgItem(h, IDOK), n > 0);
    EnableWindow(GetDlgItem(h, 13), n == 1);
    EnableWindow(GetDlgItem(h, 14), can);
    EnableWindow(GetDlgItem(h, 18), n == 1 && can);
    EnableWindow(GetDlgItem(h, 19), n > 0);
    EnableWindow(GetDlgItem(h, 20), n == 1);
    wchar_t msg[128];
    swprintf(msg, COUNT(msg), L"%d of %d room types selected", n, count(d->types));
    SetDlgItemTextW(h, 17, msg);
}
static void fill_type_list(HWND h, RoomTypePanel *d, Json *keep, bool added) {
    HWND list = GetDlgItem(h, 10);
    d->filling = true;
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    Json *old = d->types;
    Json *types = d->types = plan_room_types(d->model);
    Json *edits = get(d->model, "roomTypeEdits");
    int first = -1;
    Setting functions = {.options = ROOM_FUNCTIONS};
    EACH (types, i) {
        Json *t = at(types, i);
        wchar_t name[1024], fn[256];
        wide(name, COUNT(name), text(t, "label"));
        char value[512];
        for (int k = 0; field_choice(&functions, k, value, sizeof value, fn); k++)
            if (is(t, "fn", value))
                break;
        const wchar_t *cells[] = {name, fn, flag(t, "living") ? L"Yes" : L"No",
                                  flag(t, "conditioned") ? L"Yes" : L"No",
                                  flag(t, "custom")   ? L"Plan"
                                  : get(edits, id(t)) ? L"Edited"
                                                      : L"Built in"};
        int row = report_row(list, cells, COUNT(cells));
        bool pick = added  ? !find_id(old, id(t))
                    : keep ? find_id(keep, id(t)) != NULL
                           : d->initial && is(t, "id", d->initial);
        if (row >= 0 && pick) {
            ListView_SetItemState(list, row, LVIS_SELECTED, LVIS_SELECTED);
            if (first < 0)
                first = row;
        }
    }
    drop(old);
    if (first < 0 && count(types)) {
        first = 0;
        ListView_SetItemState(list, 0, LVIS_SELECTED, LVIS_SELECTED);
    }
    if (first >= 0) {
        ListView_SetItemState(list, first, LVIS_FOCUSED, LVIS_FOCUSED);
        ListView_SetSelectionMark(list, first);
        ListView_EnsureVisible(list, first, FALSE);
    }
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(list, NULL, TRUE);
    bool deleted = false;
    EACH (edits, i)
        if (flag(at(edits, i), "deleted")) {
            deleted = true;
            break;
        }
    EnableWindow(GetDlgItem(h, 15), deleted);
    d->filling = false;
    update_type_list(h, d);
}
static INT_PTR CALLBACK type_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    RoomTypePanel *d = (RoomTypePanel *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {
            {10, GROW_X | GROW_Y}, {IDOK, MOVE_X}, {12, MOVE_X},          {13, MOVE_X},
            {14, MOVE_X},          {15, MOVE_X},   {16, MOVE_X},          {17, GROW_X | MOVE_Y},
            {18, MOVE_X},          {19, MOVE_X},   {20, MOVE_X | MOVE_Y}, {IDCANCEL, MOVE_X | MOVE_Y},
            {IDHELP, MOVE_X}};
        d = (RoomTypePanel *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        HWND list = GetDlgItem(h, 10);
        ShowWindow(GetDlgItem(h, 20), d->model != plan() ? SW_SHOW : SW_HIDE);
        ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP |
                                                    LVS_EX_GRIDLINES);
        type_table(list);
        fill_type_list(h, d, NULL, false);
        SetFocus(list);
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            type_table(GetDlgItem(h, 10));
        return TRUE;
    }
    if (msg == WM_COMMAND && LOWORD(wp) == IDHELP) {
        native_prompt(h, type_help, L"Help for Room Type Defaults", MB_OK | MB_ICONINFORMATION);
        return TRUE;
    }
    if (msg == WM_NOTIFY && wp == 10 && !d->filling) {
        NMHDR *header = (NMHDR *)lp;
        if (header->code == LVN_ITEMCHANGED)
            update_type_list(h, d);
        if (header->code == NM_DBLCLK && ((NMITEMACTIVATE *)header)->iItem >= 0)
            SendMessageW(h, WM_COMMAND, IDOK, 0);
        if (header->code == LVN_KEYDOWN) {
            WORD vk = ((NMLVKEYDOWN *)lp)->wVKey;
            int cmd = vk == VK_DELETE                            ? 14
                      : vk == VK_F2                              ? 18
                      : vk == 'A' && GetKeyState(VK_CONTROL) < 0 ? 16
                                                                 : 0;
            if (cmd && IsWindowEnabled(GetDlgItem(h, cmd)))
                SendMessageW(h, WM_COMMAND, cmd, 0);
        }
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    HWND list = GetDlgItem(h, 10);
    int cmd = LOWORD(wp);
    if (cmd == IDCANCEL) {
        EndDialog(h, 0);
        return TRUE;
    }
    if (cmd == 16 || cmd == 19) {
        d->filling = true;
        ListView_SetItemState(list, -1, cmd == 16 ? LVIS_SELECTED : 0, LVIS_SELECTED);
        d->filling = false;
        update_type_list(h, d);
        return TRUE;
    }
    if (cmd == 20) {
        int k = ListView_GetNextItem(list, -1, LVNI_SELECTED);
        if (k >= 0 && ListView_GetSelectedCount(list) == 1) {
            snprintf(d->choice, sizeof d->choice, "%s", id(at(d->types, k)));
            EndDialog(h, 1);
        }
        return TRUE;
    }
    if (cmd != IDOK && cmd != 18 && (cmd < 12 || cmd > 15))
        return FALSE;
    if (!IsWindowEnabled(GetDlgItem(h, cmd)))
        return TRUE;
    Json *chosen = node(ARRAY);
    if (cmd != 12)
        for (int i = ListView_GetNextItem(list, -1, LVNI_SELECTED); i >= 0;
             i = ListView_GetNextItem(list, i, LVNI_SELECTED))
            push(chosen, copy(at(d->types, i)));
    Json *request = NULL;
    if (cmd == 14 || cmd == 15) {
        int n = 0;
        Json *tags = get(d->model, "roomTags");
        EACH (tags, k)
            if (!is(at(tags, k), "type", "unspecified") && find_id(chosen, text(at(tags, k), "type")))
                n++;
        wchar_t confirm[256];
        swprintf(confirm, COUNT(confirm),
                 L"Remove the selected room types from this plan? %d rooms will become Unspecified.", n);
        if (cmd == 15 ||
            native_prompt(h, confirm, L"Room Types", MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2) == IDYES) {
            request = node(OBJECT);
            setbool(request, cmd == 15 ? "_restoreDeleted" : "_delete", true);
        }
    } else if (cmd == 12 || count(chosen))
        request = type_fields(h, d->model, chosen, cmd == 13, cmd == 18);
    if (request) {
        bool ok = edit_room_types(d->model, chosen, request, cmd == 13);
        if (d->model == plan()) {
            if (ok)
                changed(true);
            d->model = plan();
        } else if (!ok)
            native_prompt(h, L"The room type could not be saved. Check the selected materials.", L"Room Types",
                          MB_ICONINFORMATION);
        fill_type_list(h, d, chosen, ok && (cmd == 12 || cmd == 13));
    }
    drop(request);
    drop(chosen);
    return TRUE;
}
static void type_editor(HWND owner, Json *model, const char *initial, char *choice) {
    RoomTypePanel d = {.model = model, .initial = initial};
    if (native_dialog(app.instance, MAKEINTRESOURCEW(213), owner, type_dialog, (LPARAM)&d) == 1 && choice)
        strcpy(choice, d.choice);
    drop(d.types);
}
bool room_command(int cmd) {
    if (cmd == ROOM_DEFINITIONS) {
        type_editor(app.main, plan(), NULL, NULL);
        return true;
    }
    if (cmd == AUTO_ROOM_NAMES) {
        auto_rooms();
        return true;
    }
    if (cmd == CEILING_PLANE) {
        start_variant(LINE_TOOL, cmd, node(OBJECT));
        return true;
    }
    if (cmd == DELETE_CEILINGS) {
        Json *planes = get(plan(), "ceilingPlanes");
        if (can_delete_ceilings() &&
            native_prompt(app.main, L"Delete ceiling planes on all floors? Locked planes will stay.",
                          L"Ceiling Planes", MB_YESNO | MB_ICONQUESTION) == IDYES) {
            select_one(NULL);
            for (int i = count(planes) - 1; i >= 0; i--)
                if (!item_locked(at(planes, i)))
                    erase(plan(), at(planes, i));
            changed(true);
        }
        return true;
    }
    if (cmd >= CEILING_MENU && cmd <= NO_CEILING) {
        int current = selected_ceiling();
        if (!current) {
            if (app.status)
                SetWindowTextW(app.status, L"Select one or more unlocked rooms first.");
            return true;
        }
        if (cmd == CEILING_MENU) {
            Json *rows = node(ARRAY);
            for (int i = 0; i < COUNT(ceiling_types); i++)
                list_row(rows, action_name(FLAT_CEILING + i), "");
            int n =
                choose_item(NULL, L"Ceiling Type", rows, current > 0 ? current - FLAT_CEILING : 0, L"Apply");
            drop(rows);
            if (n < 0)
                return true;
            cmd = FLAT_CEILING + n;
        }
        int n = 0;
        Json **tags = resize(NULL, (size_t)selection_count() * sizeof *tags);
        for (int i = 0; i < selection_count(); i++) {
            int k = room_index(selected_at(i));
            if (k >= 0 && ceiling_editable(selected_at(i)) &&
                set_room_ceiling(&app.faces, k, ceiling_types[cmd - FLAT_CEILING], 0))
                tags[n++] = app.faces.room[k].tag;
        }
        if (n) {
            select_one(tags[0]);
            for (int i = 1; i < n; i++)
                toggle_selection(tags[i]);
            changed(true);
        }
        free(tags);
        return true;
    }
    return false;
}
bool place_ceiling_plane(V at0) {
    Json *d = app.tool_options;
    if (app.variant != CEILING_PLANE || !get(d, "a"))
        return false;
    if (layer_locked("ceiling-planes")) {
        if (app.status)
            SetWindowTextW(app.status, L"Unlock the Ceiling Planes layer first.");
        return true;
    }
    V a = pt(d, "a"), b = pt(d, "b"), up = perp(unit(sub(b, a)));
    double depth = dot(sub(at0, a), up);
    if (fabs(depth) < 6 || dist(a, b) < 6)
        return true;
    if (depth < 0)
        up = mul(up, -1);
    V probe = add(mul(add(a, b), .5), mul(up, 4));
    int index = room_at(&app.faces, probe);
    double h = ceiling_base(&app.faces, index, num(floor_data(), "height"));
    Json *o = create(plan(), "ceilingPlanes", level_id());
    setpt(o, "a", a);
    setpt(o, "b", b);
    setpt(o, "up", up);
    setnum(o, "depth", round_height(fabs(depth)));
    setnum(o, "height", clamp(h, 12, 1200));
    setnum(o, "pitch", clamp(number(d, "pitch", plane_pitch()), 0, 24));
    rooms_under_plane(o, true);
    unset(d, "a");
    unset(d, "b");
    select_one(o);
    changed(true);
    return true;
}
