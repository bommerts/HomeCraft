#include "desktop.h"

#define MAX_ROWS 8192
Json *schedule_definition(const char *key) {
    return find_id(get(app.lib.data, "schedules"), key);
}
static const char *value(Json *o, const char *key, const char *fallback) {
    const char *s = text(o, key);
    return *s ? s : fallback;
}
static void append_unique(Json *r, const char *key, const char *s, const char *sep) {
    if (!*s)
        return;
    /* Names such as Hall / Loft contain the separator. Compare whole
       names before joining them for display. */
    char part_key[80];
    snprintf(part_key, sizeof part_key, "_values_%s", key);
    Json *values = ensure(r, part_key, ARRAY);
    EACH (values, i)
        if (SAME(str(at(values, i)), s))
            return;
    const char *prev = text(r, key);
    if (strlen(prev) + strlen(s) + strlen(sep) >= 4096)
        return;
    push(values, string_value(s));
    char out[4096];
    snprintf(out, sizeof out, "%s%s%s", prev, *prev ? sep : "", s);
    setstr(r, key, out);
}
static void dimension_text(Json *p, Json *row, const char *key, double x) {
    char buf[64];
    plan_length(buf, x, p);
    setstr(row, key, buf);
}
static void size_text(Json *p, Json *r, const char *key, double a, double b, double c) {
    char w[64], d[64], h[64], size[208];
    plan_length(w, a, p);
    plan_length(d, b, p);
    plan_length(h, c, p);
    if (c > 0)
        snprintf(size, sizeof size, "%s × %s × %s", w, d, h);
    else
        snprintf(size, sizeof size, "%s × %s", w, d);
    setstr(r, key, size);
}
static int sort_location(const void *x, const void *y) {
    const Room *a = *(Room *const *)x, *b = *(Room *const *)y;
    double diff = a->label.y - b->label.y;
    if (fabs(diff) < .0001)
        diff = a->label.x - b->label.x;
    return (diff > 0) - (diff < 0);
}
static const char *finish_label(Json *p, Json *o, const char *key, const char *fallback) {
    const char *mat = surface_override(p, o, key);
    if (!mat || !*mat)
        mat = fallback;
    return value(material_def(app.lib, p, mat), "name", mat);
}
static void room_rows(Json *p, Json *l, Faces *f, int floor, Json *rows) {
    Room **ordered = resize(NULL, sizeof(Room *) * (size_t)(f->n + 1));
    int n = 0;
    for (int i = 0; i < f->n; i++)
        if (f->room[i].area >= 144)
            ordered[n++] = f->room + i;
    qsort(ordered, (size_t)n, sizeof(Room *), sort_location);
    for (int i = 0; i < n && count(rows) < MAX_ROWS; i++) {
        Room *room = ordered[i];
        int index = (int)(room - f->room);
        Json *r = push(rows, node(OBJECT)), *tag = room->tag;
        const char *kind = room_kind(app.lib, p, tag), *type = text(tag, "type");
        bool exterior = SAME(kind, "exterior"), open = SAME(kind, "open-below");
        char number0[40];
        snprintf(number0, sizeof number0, "%d%02d", floor, i + 1);
        setstr(r, "no", number0);
        setstr(r, "name", room_name(app.lib, p, tag));
        setstr(r, "floor", text(l, "name"));
        if (!SAME(type, "unspecified")) {
            const char *label = text(find_id(get(app.lib.data, "rooms"), type), "label");
            setstr(r, "type", value(get(get(p, "roomTypeEdits"), type), "label", label));
        }
        setnum(r, "area", room->area);
        double len = 0;
        for (int j = 0; j < room->n; j++) {
            len += dist(room->p[j], room->p[(j + 1) % room->n]);
            if (exterior)
                continue;
            Stretch e = f->edge[room->edges[j] / 2];
            bool left = e.left == index;
            const char *side = left ? "left" : "right";
            char slot[128];
            const char *mat = surface_override(p, e.wall, side);
            if (!mat || !*mat)
                mat = surface_default(app.lib, p, e.wall, side);
            if (!mat || !*mat)
                mat = "paint-white";
            if (face_slot(f, e.wall, left, index, slot)) {
                const char *override = surface_override(p, e.wall, slot);
                if (override && *override)
                    mat = override;
            }
            append_unique(r, "wallFinish", value(material_def(app.lib, p, mat), "name", mat), ", ");
        }
        setnum(r, "perimeter", len);
        setstr(r, "finish",
               open ? "-"
                    : finish_label(p, tag, "floor", value(get(tag, "typeApplied"), "floor", "floor-oak")));
        if (!exterior && !SAME(kind, "attic")) {
            double h = ceiling_base(f, index, num(l, "height"));
            setnum(r, "ceiling", h);
            setnum(r, "volume",
                   units(p) >= MM ? round(room->area * h / 6102.3744094732284) / 10
                                  : round(room->area * h / 1728));
            if (!open)
                setstr(r, "ceilingFinish", finish_label(p, tag, "ceiling", "paint-ceiling"));
        }
        Json *mold = room_moldings(app.lib, p, tag);
        EACH (mold, k) {
            Json *m = at(mold, k);
            const char *key = text(m, "type"), *profile = text(m, "profile");
            if (SAME(key, "base") || SAME(key, "crown")) {
                Json *def = find_id(property(app.lib.data, "trim.profiles"), profile);
                append_unique(r, key, value(def, "label", profile), ", ");
            }
        }
        drop(mold);
        const char *fallbacks[] = {"base", "crown", "ceiling", "ceilingFinish", "wallFinish", "volume"};
        for (int k = 0; k < COUNT(fallbacks); k++)
            if (!get(r, fallbacks[k]))
                setstr(r, fallbacks[k], "-");
    }
    free(ordered);
}
static int by_type(const void *x, const void *y) {
    Json *a = *(Json *const *)x, *b = *(Json *const *)y;
    int diff = _stricmp(text(a, "type"), text(b, "type"));
    if (diff)
        return diff;
    double delta = num(b, "_thick") - num(a, "_thick");
    if (!delta)
        delta = num(a, "_index") - num(b, "_index");
    return (delta > 0) - (delta < 0);
}
static int by_name(const void *x, const void *y) {
    return _stricmp(text(*(Json *const *)x, "name"), text(*(Json *const *)y, "name"));
}
static void wall_rows(Json *p, Json *l, Faces *f, Json *rows) {
    int start = count(rows);
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", id(l)))
            continue;
        if (count(rows) >= MAX_ROWS)
            break;
        Json *r = push(rows, node(OBJECT)), *type = find_id(get(p, "wallTypes"), text(w, "typeId"));
        const char *kind = value(get(app.lib.data, "wallKinds"), text(w, "kind"),
                                 is(w, "kind", "half") ? "Half Wall" : "Wall");
        setstr(r, "kind", kind);
        setstr(r, "type", value(type, "name", kind));
        setstr(r, "floor", text(l, "name"));
        setnum(r, "_index", i);
        setnum(r, "_thick", num(w, "thickness"));
        dimension_text(p, r, "thickness", num(w, "thickness"));
        dimension_text(p, r, "height", num(w, "height"));
        double len = length(vec(w));
        setnum(r, "length", len);
        setnum(r, "area", len * (wall_top(w, 0) + wall_top(w, len)) * .5);
        bool ext = *text(w, "extSide") != 0;
        for (int j = 0; !ext && j < f->edges; j++) {
            Stretch e = f->edge[j];
            if (e.wall == w &&
                (dim_exterior(e) || (is(w, "kind", "deck-railing") && (e.left >= 0) != (e.right >= 0))))
                ext = true;
        }
        setstr(r, "location", ext ? "Exterior" : "Interior");
    }
    if (count(rows) > start)
        qsort(rows->child + start, (size_t)(count(rows) - start), sizeof(Json *), by_type);
    for (int i = start; i < count(rows); i++) {
        char mark[32];
        snprintf(mark, sizeof mark, "W%02d", i + 1);
        setstr(at(rows, i), "no", mark);
    }
}
static const char *room_at_label(Json *p, Faces *f, V pos) {
    int room = room_at(f, pos);
    return room >= 0 ? room_name(app.lib, p, f->room[room].tag) : "";
}
static void furniture_rows(Json *p, Json *l, Faces *f, Json *rows) {
    Json *items = get(p, "objects");
    int first = count(rows);
    EACH (items, i) {
        Json *o = at(items, i);
        if (!is(o, "levelId", id(l)))
            continue;
        Json *item = definition(app.lib, o);
        const char *category = text(item, "category");
        if (strncmp(category, "Furniture", 9) && strncmp(category, "Decor", 5))
            continue;
        if (count(rows) >= MAX_ROWS)
            break;
        const char *subcat = strchr(category, '/');
        Json *r = push(rows, node(OBJECT));
        setstr(r, "name", value(o, "label", text(item, "name")));
        setstr(r, "category", subcat ? subcat + 1 : category);
        size_text(p, r, "size", num(o, "width"), num(o, "depth"), num(o, "height"));
        setstr(r, "floor", text(l, "name"));
        setstr(r, "room", room_at_label(p, f, xy(o)));
    }
    if (count(rows) > first)
        qsort(rows->child + first, (size_t)(count(rows) - first), sizeof(Json *), by_name);
    for (int i = first; i < count(rows); i++) {
        char mark[32];
        snprintf(mark, sizeof mark, "F%02d", i + 1);
        setstr(at(rows, i), "no", mark);
    }
}
static void notes_for_level(Json *p, Json *l, Faces *f, Json *rows, Json *numbers) {
    Json *items = get(p, "annotations");
    EACH (items, i) {
        Json *o = at(items, i);
        if (!is(o, "levelId", id(l)) || !is(o, "kind", count(numbers) ? "note" : "callout") || !get(o, "at"))
            continue;
        if (count(rows) >= MAX_ROWS)
            break;
        Json *r = push(rows, node(OBJECT));
        setnum(r, "no", number(numbers, id(o), count(rows)));
        char *s = expand_text(p, id(l), text(o, "text"));
        for (char *c = s; *c; c++)
            if (*c == '\n' || *c == '\r')
                *c = ' ';
        setstr(r, "note", s);
        free(s);
        setstr(r, "floor", text(l, "name"));
        setstr(r, "room", room_at_label(p, f, pt(o, "at")));
    }
}
static int by_number(const void *x, const void *y) {
    double d = num(*(Json *const *)x, "no") - num(*(Json *const *)y, "no");
    return (d > 0) - (d < 0);
}

void opening_size(Json *p, Json *o, char size[80]) {
    double w = num(o, "width"), h = num(o, "height");
    if (units(p) >= MM)
        snprintf(size, 80, "%.0fx%.0f", round(w * 25.4), round(h * 25.4));
    else {
        int a = (int)clamp(round(w), 0, 1e7), b = (int)clamp(round(h), 0, 1e7);
        snprintf(size, 80, "%d%d%d%d", a / 12, a % 12, b / 12, b % 12);
    }
}
Json *bay_components(Json *o) {
    Json *spec = definition(app.lib, o);
    if (!is(spec, "family", "bow") && !is(spec, "family", "bay") && !is(spec, "family", "box"))
        return NULL;
    Json *r = opening_details(o);
    if (is(r, "bayLabel", "single")) {
        drop(r);
        return NULL;
    }
    V points[13];
    int n = bay_profile(o, r, points);
    Json *parts = node(ARRAY);
    for (int i = 0; i < n; i++) {
        double width = dist(points[i], points[i + 1]) - (i ? 1.75 : .5) - (i + 1 == n ? .5 : 1.75);
        if (width < 6)
            continue;
        const char *style = bay_style(r, i, n);
        Json *part = push(parts, node(OBJECT));
        char buf[640];
        snprintf(buf, sizeof buf, "%s#%d", id(o), i);
        setstr(part, "id", buf);
        setstr(part, "wallId", text(o, "wallId"));
        setstr(part, "kind", "window");
        setstr(part, "style", style);
        setstr(part, "partOf", text(spec, "label"));
        setnum(part, "width", round(width));
        setnum(part, "height", num(o, "height"));
        setnum(part, "sill", num(o, "sill"));
        setnum(part, "offset", num(o, "offset"));
        setstr(part, "glass", value(o, "glass", text(r, "glass")));
        setstr(part, "lites", value(o, "lites", text(r, "lites")));
        setpt(part, "a", points[i]);
        setpt(part, "b", points[i + 1]);
    }
    drop(r);
    return parts;
}
static const char *handing(Json *o, Json *r, Json *spec) {
    bool right = flag(o, "hingeAtB"), pair = flag(r, "pair");
    int n = (int)number(spec, "panels", 1);
    if (is(r, "family", "hinged") || is(r, "family", "entry") || is(r, "family", "shower"))
        return pair ? "Pair" : right == flag(o, "swingRight") ? "RH" : "LH";
    if (is(r, "family", "double"))
        return "Pair";
    if (is(r, "family", "sliding"))
        return n == 3 ? "OXO" : right ? "OX" : "XO";
    if (is(r, "family", "bypass"))
        return "Bypass";
    if (is(r, "family", "pocket"))
        return pair ? "Pair" : right ? "Pocket right" : "Pocket left";
    if (is(r, "family", "bifold"))
        return num(r, "bifoldPanels") == 4 ? "Pair" : right ? "RH" : "LH";
    if (is(r, "family", "barn"))
        return right ? "Slides right" : "Slides left";
    if (is(r, "family", "garage"))
        return "Overhead";
    if (is(r, "family", "casement"))
        return n == 1 ? (right ? "RH" : "LH") : n == 2 ? "LH/RH" : "LH/F/RH";
    if (is(r, "family", "win-sliding"))
        return n == 3 ? "XOX" : "XO";
    if (is(r, "family", "awning"))
        return "Top hinged";
    if (is(r, "family", "hopper"))
        return "Bottom hinged";
    if (is(r, "family", "single-hung") || is(r, "family", "double-hung"))
        return "Hung";
    return "-";
}
static void opening_name(Json *row, Json *o, Json *r, Json *spec) {
    Json *parts = opening_parts(o);
    char label[2048];
    if (parts) {
        strcpy(label, "Mulled Unit (");
        EACH (parts, i) {
            const char *name = text(definition(app.lib, at(parts, i)), "label");
            size_t n = strlen(label);
            if (n + strlen(name) + 6 >= sizeof label)
                break;
            snprintf(label + n, sizeof label - n, "%s%s", i ? " + " : "", name);
        }
        strcat(label, ")");
        drop(parts);
    } else {
        const char *title = text(spec, "label");
        bool pair = flag(r, "pair") && (is(r, "family", "hinged") || is(r, "family", "pocket"));
        pair |= num(r, "bifoldPanels") == 4 && !strstr(title, "Double");
        bool arch = num(r, "rise") > 0 && !strstr(title, "Arch") && !strstr(title, "Round") &&
                    !strstr(title, "Eyebrow");
        snprintf(label, sizeof label, "%s%s%s%s%s", pair ? "Double " : "", title, arch ? " (" : "",
                 arch ? text(r, "arch") : "", arch ? " top)" : "");
        if (*text(o, "partOf"))
            snprintf(label, sizeof label, "%s (%s component)", title, text(o, "partOf"));
    }
    setstr(row, "style", label);
}
static void opening_row(Json *p, Json *l, int floor, Json *w, Json *o, Faces *faces, Json *rows, bool sum) {
    if (count(rows) >= MAX_ROWS)
        return;
    Json *a = node(OBJECT), *r = opening_details(o), *spec = definition(app.lib, o);
    bool window = is(o, "kind", "window");
    int sides[2];
    bool exterior = opening_rooms(faces, w, o, sides);
    char size[80];
    opening_size(p, o, size);
    setstr(a, "size", value(o, "labelText", size));
    dimension_text(p, a, "width", num(o, "width"));
    dimension_text(p, a, "height", num(o, "height"));
    opening_name(a, o, r, spec);
    setstr(a, "swing", handing(o, r, spec));
    bool glazed = flag(spec, "glazed") || (is(r, "family", "garage") && flag(r, "garageWindows"));
    char glass[128] = "-";
    if (glazed) {
        bool lites = !is(r, "lites", "none") && *text(r, "lites");
        snprintf(glass, sizeof glass, "%s%s%s%s",
                 is(r, "glass", "frosted")  ? "Frosted"
                 : is(r, "glass", "tinted") ? "Tinted"
                                            : "Clear",
                 lites ? ", " : "", lites ? text(r, "lites") : "", lites ? " lites" : "");
    }
    setstr(a, "glass", glass);
    if (flag(r, "tempered") && (glazed || window))
        append_unique(a, "notes", "Tempered", ", ");
    if (window && flag(r, "egress"))
        append_unique(a, "notes", "Egress", ", ");
    if (!window && flag(r, "fireDoor"))
        append_unique(a, "notes", "Fire door", ", ");
    if (!get(a, "notes"))
        setstr(a, "notes", "-");
    if (window) {
        dimension_text(p, a, "sill", num(o, "sill"));
        dimension_text(p, a, "top", num(o, "height") + num(o, "sill"));
        char u[32] = "-";
        if (get(r, "uFactor") && get(r, "uFactor")->kind == NUMBER)
            snprintf(u, sizeof u, "%.2f", num(r, "uFactor"));
        setstr(a, "ufactor", u);
    }
    setstr(a, "location", exterior ? "Exterior" : "Interior");
    setnum(a, "_width", num(o, "width"));
    setnum(a, "_height", num(o, "height"));
    Json *hit = NULL;
    if (sum)
        EACH (rows, i) {
            Json *b = at(rows, i);
            bool same = true;
            EACH (a, j) {
                Json *field = at(a, j), *other = get(b, field->key);
                if (!other || other->number != field->number || !SAME(str(other), str(field))) {
                    same = false;
                    break;
                }
            }
            if (same) {
                hit = b;
                break;
            }
        }
    if (hit) {
        drop(a);
        a = hit;
    } else {
        push(rows, a);
        setnum(a, "_floor", floor);
        setbool(a, "_door", is(o, "kind", "door"));
        setnum(a, "_index", count(rows));
    }
    setnum(a, "qty", num(a, "qty") + 1);
    append_unique(a, "level", text(l, "name"), ", ");
    for (int k = 0; k < 2; k++)
        if (sides[k] >= 0)
            append_unique(a, "room", room_name(app.lib, p, faces->room[sides[k]].tag), " / ");
    push(ensure(a, "refs", ARRAY), string_value(id(o)));
    drop(r);
}
static int opening_order(const void *x, const void *y) {
    Json *a = *(Json *const *)x, *b = *(Json *const *)y;
    double d = num(a, "_floor") - num(b, "_floor");
    if (!d)
        d = flag(b, "_door") - flag(a, "_door");
    if (!d)
        d = num(b, "_width") - num(a, "_width");
    if (!d)
        d = num(a, "_index") - num(b, "_index");
    return (d > 0) - (d < 0);
}
static Json *opening_rows(Json *p, bool window, bool *limited) {
    Json *a = node(ARRAY), *levels = get(p, "levels"), *openings = get(p, "openings");
    bool sum = option(get(app.prefs, "doorWindowLibrary"), "sumSimilar",
                      option(app.prefs, "doorWindowLibrary.sumSimilar", true));
    EACH (levels, k) {
        Json *l = at(levels, k);
        Faces f = {0};
        bool ready = false;
        EACH (openings, i) {
            Json *o = at(openings, i), *w = host(p, o);
            if (is(o, "kind", "window") != window || !is(w, "levelId", id(l)))
                continue;
            if (!ready) {
                ready = true;
                f = detect(p, id(l));
            }
            Json *parts = bay_components(o);
            if (count(parts)) {
                EACH (parts, j)
                    opening_row(p, l, k, w, at(parts, j), &f, a, sum);
            } else
                opening_row(p, l, k, w, o, &f, a, sum);
            drop(parts);
        }
        if (f.limited || count(a) >= MAX_ROWS)
            *limited = true;
        free_faces(&f);
    }
    if (count(a) > 1)
        qsort(a->child, (size_t)count(a), sizeof(Json *), opening_order);
    Json *labels = get(get(settings(p), "scheduleLabels"), window ? "window" : "door");
    EACH (a, i) {
        Json *r = at(a, i);
        char mark[96];
        format_utf8(mark, sizeof mark, "%.64s%.0f",
                    get(labels, "prefix") ? text(labels, "prefix")
                    : window              ? "W"
                                          : "D",
                    clamp(round(number(labels, "start", 1)), 0, 1e7) + i);
        setstr(r, "mark", mark);
        if (!get(r, "room"))
            setstr(r, "room", "-");
    }
    return a;
}
Json *opening_marks(Json *p) {
    Json *marks = node(OBJECT);
    for (int i = 0; i < 2; i++) {
        bool limited = false;
        Json *rows = opening_rows(p, i != 0, &limited);
        EACH (rows, k) {
            Json *r = at(rows, k), *ids = get(r, "refs");
            EACH (ids, j)
                setstr(marks, str(at(ids, j)), text(r, "mark"));
        }
        drop(rows);
    }
    return marks;
}

typedef struct {
    int floor, order;
    const char *role, *member, *size;
    double length;
} Cut;
static int cut_order(const void *x, const void *y) {
    const Cut *a = x, *b = y;
    int d = a->floor - b->floor;
    if (!d)
        d = a->order - b->order;
    if (!d)
        d = strcmp(a->role, b->role);
    if (!d)
        d = strcmp(a->size, b->size);
    if (!d)
        d = (a->length > b->length) - (a->length < b->length);
    return d;
}
static int level_position(Json *p, const char *key) {
    Json *levels = get(p, "levels");
    EACH (levels, i)
        if (is(at(levels, i), "id", key))
            return i;
    return -1;
}
static Json *frame_rows(Json *p, bool *limited) {
    Json *rows = node(ARRAY), *levels = get(p, "levels");
    HouseFrame f = build_frame(p, FRAME_EVERY, false, NULL);
    Cut *cuts = resize(NULL, ((size_t)f.n + 1) * sizeof(*cuts));
    for (int i = 0; i < f.n; i++) {
        Timber *m = &f.items[i];
        Json *roles = get(app.lib.data, "timberRoles");
        int order = 0;
        while (order < count(roles) && !SAME(at(roles, order)->key, m->role))
            order++;
        const Lumber *stock = lumber(m->size);
        cuts[i] = (Cut){level_position(p, id(m->level)),
                        order,
                        m->role,
                        value(roles, m->role, m->role),
                        SAME(stock->size, m->size) ? stock_label(stock) : m->size,
                        round(timber_length(m) * 8 + 1e-8) / 8};
    }
    qsort(cuts, (size_t)f.n, sizeof(*cuts), cut_order);
    for (int i = 0; i < f.n;) {
        int j = i + 1;
        while (j < f.n && !cut_order(cuts + i, cuts + j))
            j++;
        if (count(rows) >= MAX_ROWS) {
            *limited = true;
            break;
        }
        Json *r = push(rows, node(OBJECT));
        setstr(r, "floor", text(at(levels, cuts[i].floor), "name"));
        setstr(r, "member", cuts[i].member);
        setstr(r, "size", cuts[i].size);
        dimension_text(p, r, "length", cuts[i].length);
        setnum(r, "count", j - i);
        i = j;
    }
    *limited |= f.limited;
    free(cuts);
    free_frame(&f);
    return rows;
}
void mep_capacity(Json *r, Json *o, Json *it) {
    static const char *keys[] = {"gallons", "fuel",  "btu", "afue", "tons",
                                 "seer",    "watts", "cfm", "face", "pints"};
    static const char *suffix[] = {" gal",   "",   " BTU/h", "% AFUE", " ton",
                                   " SEER2", " W", " CFM",   "",       " pints/day"};
    for (int i = 0; i < COUNT(keys); i++) {
        Json *field = get(get(o, "props"), keys[i]);
        if (!field)
            field = get(get(it, "defaultProps"), keys[i]);
        if (!field)
            continue;
        char s[128];
        if (i == 1 || i == 8) {
            const char *raw = str(field);
            snprintf(s, sizeof s, "%s", SAME(raw, "gas") ? "Gas" : SAME(raw, "electric") ? "Electric" : raw);
        } else if (i == 2 && field->kind == NUMBER && field->number >= 1000 && field->number < 1e9 &&
                   floor(field->number) == field->number) {
            int n = (int)field->number;
            if (n < 1000000)
                snprintf(s, sizeof s, "%d,%03d BTU/h", n / 1000, n % 1000);
            else
                snprintf(s, sizeof s, "%d,%03d,%03d BTU/h", n / 1000000, n / 1000 % 1000, n % 1000);
        } else if (field->kind == NUMBER)
            snprintf(s, sizeof s, "%.8g%s", field->number, suffix[i]);
        else
            continue;
        append_unique(r, "rating", s, ", ");
    }
    if (!get(r, "rating"))
        setstr(r, "rating", "-");
}
static int equipment_order(const void *x, const void *y) {
    Json *a = *(Json *const *)x, *b = *(Json *const *)y;
    double d = num(a, "_rank") - num(b, "_rank");
    if (!d)
        d = num(a, "_level") - num(b, "_level");
    if (!d)
        d = num(a, "_kind") - num(b, "_kind");
    if (!d)
        d = num(b, "_width") - num(a, "_width");
    if (d)
        return d > 0 ? 1 : -1;
    int cmp = _stricmp(text(a, "category"), text(b, "category"));
    if (!cmp)
        cmp = _stricmp(text(a, "name"), text(b, "name"));
    if (!cmp)
        cmp = (int)(num(a, "_order") - num(b, "_order"));
    return cmp;
}
static void connection_text(Json *r, Json *ports) {
    const char *types[] = {"wh-cold", "hot", "cold", "drain", "gas"};
    const char *labels[] = {"", "HW", "CW", "DR", "G"};
    int drains = 0;
    Json *parts = node(OBJECT);
    for (int k = 0; k < COUNT(types); k++)
        EACH (ports, i) {
            Json *port = at(ports, i);
            if (!is(port, "type", types[k]))
                continue;
            if (k == 0) {
                append_unique(r, "connections", "CW in, HW out", ", ");
                continue;
            }
            if (k == 3)
                drains++;
            char size[80], buf[96];
            run_size(port, false, size);
            snprintf(buf, sizeof buf, "%s %s", labels[k], size);
            append_unique(parts, k == 4 ? "gas" : "water", buf, ", ");
        }
    const char *water = text(parts, "water");
    if (drains > 1) {
        char buf[512];
        snprintf(buf, sizeof buf, "%d × (%s)", drains, water);
        append_unique(r, "connections", buf, ", ");
    } else
        append_unique(r, "connections", water, ", ");
    append_unique(r, "connections", text(parts, "gas"), ", ");
    drop(parts);
    if (!get(r, "connections"))
        setstr(r, "connections", "-");
}
static void add_equipment(Json *rows, Json *r) {
    Json *match = NULL;
    EACH (rows, i) {
        Json *z = at(rows, i);
        if (num(z, "_level") == num(r, "_level") && is(z, "_catalog", text(r, "_catalog")) &&
            is(z, "size", text(r, "size")) && is(z, "description", text(r, "description")) &&
            is(z, "mounting", text(r, "mounting")) && is(z, "connections", text(r, "connections")) &&
            is(z, "rating", text(r, "rating"))) {
            match = z;
            break;
        }
    }
    if (match) {
        setnum(match, "qty", num(match, "qty") + 1);
        if (get(r, "_length"))
            setnum(match, "_length", num(match, "_length") + num(r, "_length"));
        drop(r);
    } else {
        setnum(r, "qty", 1);
        setnum(r, "_order", count(rows));
        push(rows, r);
    }
}
static void duct_row(Json *p, Json *rows, Json *o) {
    bool flex = is(o, "kind", "flex-duct"), rect = !flex && is(o, "shape", "rect"),
         supply = is(o, "kind", "supply-duct");
    Json *r = node(OBJECT);
    char buf[240], len[64];
    int level = level_position(p, text(o, "levelId"));
    setnum(r, "_rank", 4);
    setnum(r, "_kind", flex ? 2 : supply ? 0 : 1);
    setnum(r, "_level", level);
    setstr(r, "floor", text(at(get(p, "levels"), level), "name"));
    setstr(r, "_catalog", text(o, "kind"));
    setnum(r, "_width", run_width(o));
    setnum(r, "_length", run_length(p, o));
    snprintf(buf, sizeof buf, "%s, %s", text(run_info(o), "title"),
             flex   ? "flex"
             : rect ? "rectangular"
                    : "round");
    setstr(r, "description", buf);
    setstr(r, "type", flex ? "Flex duct" : supply ? "Supply duct" : "Return duct");
    char size[80];
    run_size(o, units(p) >= MM, size);
    setstr(r, "size", size);
    plan_length(len, num(o, "z"), p);
    snprintf(buf, sizeof buf, "%s AFF", len);
    setstr(r, "mounting",
           is(o, "elevation", "ceiling")  ? "In ceiling"
           : is(o, "elevation", "joists") ? "In floor joists"
                                          : buf);
    add_equipment(rows, r);
}
static Json *equipment_rows(Json *p, bool hvac, bool *limited) {
    Json *rows = node(ARRAY), *objects = get(p, "objects"), *levels = get(p, "levels");
    EACH (objects, i) {
        Json *o = at(objects, i), *it = definition(app.lib, o), *meta = get(it, "mep");
        if (!it || (!_strnicmp(text(it, "category"), "Mechanical/HVAC", 15)) != hvac)
            continue;
        Json *ports = hvac ? NULL : mep_ports(p, o);
        if (!hvac && !is(meta, "role", "water-heater") && !is(meta, "role", "plumbing-equipment") &&
            !is(meta, "role", "plumbing-fixture") && !count(ports)) {
            drop(ports);
            continue;
        }
        if (count(rows) >= MAX_ROWS) {
            drop(ports);
            *limited = true;
            break;
        }
        Json *r = node(OBJECT);
        int level = level_position(p, text(o, "levelId"));
        int rank = is(meta, "role", "supply-register") ? 2
                   : is(meta, "role", "return-grille") ? 3
                   : is(meta, "role", "terminal")      ? 1
                                                       : 0;
        setnum(r, "_rank", rank);
        setnum(r, "_level", level);
        setstr(r, "_catalog", id(it));
        setstr(r, "floor", text(at(levels, level), "name"));
        setstr(r, "category", text(it, "category"));
        setstr(r, "name", text(it, "name"));
        const char *name = value(o, "label", text(it, "name"));
        char label[1024];
        if (!hvac && cabinet_type(o)) {
            Cabinet c = cabinet(p, o);
            Basin b[2];
            int n = cabinet_basins(c, b);
            snprintf(label, sizeof label, "%s - %s", name,
                     c.vanity ? n > 1 ? "2 lavatories" : "lavatory" : "kitchen sink");
            name = label;
        }
        setstr(r, "description", name);
        size_text(p, r, "size", num(o, "width"), num(o, "depth"), num(o, "height"));
        mep_capacity(r, o, it);
        if (hvac) {
            const char *types[] = {"Equipment", "Heating terminal", "Supply", "Return"};
            setstr(r, "type", types[rank]);
            char len[64], pos[96];
            plan_length(len, num(o, "elevation"), p);
            bool wall = is(it, "mount", "wall");
            snprintf(pos, sizeof pos, "%s%s AFF", wall ? "Wall, " : "", len);
            setstr(r, "mounting",
                   is(it, "mount", "ceiling")        ? "Ceiling"
                   : wall || num(o, "elevation") > 0 ? pos
                                                     : "Floor");
        } else
            connection_text(r, ports);
        drop(ports);
        add_equipment(rows, r);
    }
    if (hvac) {
        Json *runs = get(p, "mepRuns");
        EACH (runs, i)
            if (is(run_info(at(runs, i)), "family", "duct")) {
                if (count(rows) >= MAX_ROWS) {
                    *limited = true;
                    break;
                }
                duct_row(p, rows, at(runs, i));
            }
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof(Json *), equipment_order);
    int codes[3] = {0};
    EACH (rows, i) {
        Json *r = at(rows, i);
        int rank = (int)num(r, "_rank"), k = rank < 2 ? 0 : rank < 4 ? 1 : 2;
        char buf[96];
        snprintf(buf, sizeof buf, "%c%d", hvac ? "MGD"[k] : 'P', ++codes[k]);
        setstr(r, "mark", buf);
        if (k == 2) {
            char len[64];
            plan_length(len, num(r, "_length"), p);
            snprintf(buf, sizeof buf, "%s total", len);
            setstr(r, "rating", buf);
        }
    }
    return rows;
}

static void plant_dimensions(Json *p, Json *r, const char *key, double height, double spread) {
    char h[64], w[64], size[144];
    format_plant_size(h, height, units(p));
    format_plant_size(w, spread, units(p));
    snprintf(size, sizeof size, "%s × %s", h, w);
    setstr(r, key, size);
}
static Json *plant_rows(Json *p, bool *limited) {
    Json *rows = node(ARRAY), *data = plant_schedule(p, NULL, false), *items = get(app.lib.data, "items");
    EACH (items, i) {
        Json *it = at(items, i), *sp = get(it, "plant");
        if (!sp)
            continue;
        EACH (data, k) {
            Json *g = at(data, k);
            if (!is(g, "id", id(it)))
                continue;
            if (count(rows) >= MAX_ROWS) {
                *limited = true;
                break;
            }
            Json *r = push(rows, node(OBJECT)), *zones = get(sp, "zones"), *sun = get(sp, "sun");
            setnum(r, "qty", num(g, "qty"));
            setstr(r, "name", text(sp, "name"));
            setstr(r, "botanical", text(sp, "botanical"));
            setstr(r, "type", text(get(app.lib.data, "plantTypes"), text(sp, "type")));
            plant_dimensions(p, r, "size", num(g, "height"), num(g, "spread"));
            plant_dimensions(p, r, "mature", num(sp, "height"), num(sp, "spread"));
            char buf[512];
            if (count(zones) == 2) {
                snprintf(buf, sizeof buf, "%g–%g", at(zones, 0)->number, at(zones, 1)->number);
                setstr(r, "zones", buf);
            }
            EACH (sun, j) {
                const char *s = str(at(sun, j));
                append_unique(r, "_sun",
                              SAME(s, "full")   ? "Full sun"
                              : SAME(s, "part") ? "Part shade"
                                                : "Shade",
                              ", ");
            }
            snprintf(buf, sizeof buf, "%s / %s", text(r, "_sun"),
                     is(sp, "water", "medium") ? "Medium"
                     : is(sp, "water", "low")  ? "Low"
                                               : "High");
            setstr(r, "needs", buf);
        }
    }
    drop(data);
    return rows;
}
Json *schedule_data(Json *p, const char *key, bool *limited) {
    bool capped = false;
    if (!limited)
        limited = &capped;
    *limited = false;
    if (SAME(key, "window-schedule") || SAME(key, "door-schedule"))
        return opening_rows(p, SAME(key, "window-schedule"), limited);
    if (SAME(key, "plants"))
        return plant_rows(p, limited);
    if (SAME(key, "framing"))
        return frame_rows(p, limited);
    if (SAME(key, "plumbing-fixture-schedule") || SAME(key, "hvac-schedule"))
        return equipment_rows(p, SAME(key, "hvac-schedule"), limited);
    Json *rows = NULL;
    if (SAME(key, "cabinet-schedule")) {
        rows = cabinet_schedule(p, NULL);
        EACH (rows, i) {
            Json *r = at(rows, i);
            setstr(r, "label", text(r, "code"));
        }
    } else if (SAME(key, "fixtures")) {
        rows = fixture_schedule(p, NULL);
        EACH (rows, i) {
            Json *r = at(rows, i), *o = find_id(get(p, "objects"), id(r));
            setstr(r, "item", value(o, "label", text(r, "name")));
            setnum(r, "_rank", is(r, "kind", "Appliance") ? 0 : is(r, "kind", "Plumbing") ? 1 : 2);
            setnum(r, "_order", i);
        }
        if (count(rows) > 1)
            qsort(rows->child, (size_t)count(rows), sizeof(Json *), equipment_order);
        EACH (rows, i)
            setnum(at(rows, i), "no", i + 1);
    } else if (SAME(key, "electrical-schedule")) {
        rows = electrical_schedule(p, NULL);
        EACH (rows, i) {
            Json *r = at(rows, i), *levels = get(r, "levels");
            EACH (levels, j) {
                Json *field = at(levels, j);
                char path[320];
                snprintf(path, sizeof path, "level:%s", field->key);
                setnum(r, path, field->number);
            }
        }
    } else {
        rows = node(ARRAY);
        if (!schedule_definition(key))
            return rows;
        bool notes = SAME(key, "note-schedule");
        Json *numbers = notes ? note_numbers(p) : NULL, *levels = get(p, "levels");
        int floor = 0;
        EACH (levels, i) {
            Json *l = at(levels, i);
            int number0 = is(l, "kind", "floor") ? ++floor : 0;
            Faces f = detect(p, id(l));
            if (notes)
                notes_for_level(p, l, &f, rows, numbers);
            else if (SAME(key, "furniture-schedule"))
                furniture_rows(p, l, &f, rows);
            else if (SAME(key, "wall-schedule"))
                wall_rows(p, l, &f, rows);
            else
                room_rows(p, l, &f, number0, rows);
            *limited |= f.limited;
            free_faces(&f);
            if (count(rows) >= MAX_ROWS) {
                *limited = true;
                break;
            }
        }
        drop(numbers);
        if (notes && count(rows) > 1)
            qsort(rows->child, (size_t)count(rows), sizeof(Json *), by_number);
    }
    if (count(rows) > MAX_ROWS) {
        *limited = true;
        while (count(rows) > MAX_ROWS)
            remove_at(rows, count(rows) - 1);
    }
    return rows;
}
