#include "layout.h"
#include <ctype.h>

/* Paper coordinates are inches from the upper left, just like the plan's layout data. */
const PaperSize paper[10] = {{"letter", 8.5, 11},
                             {"legal", 8.5, 14},
                             {"tabloid", 11, 17},
                             {"arch-c", 18, 24},
                             {"arch-d", 24, 36},
                             {"arch-e", 36, 48},
                             {"a4", 210 / 25.4, 297 / 25.4},
                             {"a3", 297 / 25.4, 420 / 25.4},
                             {"a2", 420 / 25.4, 594 / 25.4},
                             {"a1", 594 / 25.4, 841 / 25.4}};
const DrawingScale scales[13] = {{"1/16", 192},  {"3/32", 128}, {"1/8", 96}, {"3/16", 64}, {"1/4", 48},
                                 {"3/8", 32},    {"1/2", 24},   {"3/4", 16}, {"1", 12},    {"1:200", 200},
                                 {"1:100", 100}, {"1:50", 50},  {"1:20", 20}};
int scale_index(Json *o) {
    for (int i = 0; i < COUNT(scales); i++)
        if (is(o, "scale", scales[i].name))
            return i;
    return 4;
}
PaperFrame sheet_frame(Json *layout, Json *sheet) {
    Json *d = get(layout, "defaults");
    int k = 4;
    for (int i = 0; i < COUNT(paper); i++)
        if (is(sheet, "paper", paper[i].id))
            k = i;
    bool portrait = is(sheet, "orientation", "portrait");
    double w = portrait ? paper[k].w : paper[k].h, h = portrait ? paper[k].h : paper[k].w;
    PaperFrame b = {w, h, clamp(number(d, "margin", .5), .1, fmin(w, h) / 6), 0, 0, fmax(w, h) >= 20 ? .3 : .2};
    if (!is(d, "strip", "none")) {
        if (is(d, "strip", "right") || (!is(d, "strip", "bottom") && w >= h && w >= 16.5))
            b.right = clamp(w * .09, 2.25, 3.5);
        else
            b.bottom = clamp(h * .115, .95, 1.6);
    }
    return b;
}
static V floor_box(Bounds box) {
    return v(fmax(12, box.hi.x - box.lo.x), fmax(12, box.hi.y - box.lo.y));
}
static V floor_space(PaperFrame b, bool title) {
    double x = b.m + b.pad;
    return v(b.w - 2 * x - b.right, fmax(1, b.h - 2 * x - b.bottom - (title ? .7 : 0)));
}
static void place_plan(Json *layout, Json *s, Json *o, int scale) {
    PaperFrame b = sheet_frame(layout, s);
    bool title = flag(o, "showTitle");
    V room = floor_space(b, title);
    Bounds box = sheet_plan_extent(o);
    V center = mul(add(box.lo, box.hi), .5), ext = floor_box(box);
    setnum(o, "cx", center.x);
    setnum(o, "cy", center.y);
    if (scale < 0) {
        bool metric = units(plan()) >= MM;
        scale = metric ? 9 : 0;
        for (int i = scale; i <= (metric ? 11 : 4); i++)
            if (ext.x / scales[i].divisor + .6 <= room.x + 1e-9 &&
                ext.y / scales[i].divisor + .6 <= room.y + 1e-9)
                scale = i;
    }
    setstr(o, "scale", scales[scale].name);
    V size = title ? v(fmin(room.x, ext.x / scales[scale].divisor + .6),
                       fmin(room.y, ext.y / scales[scale].divisor + .6))
                   : room;
    setxy(o, add(v(b.m + b.pad, b.m + b.pad), mul(sub(room, size), .5)));
    setnum(o, "w", size.x);
    setnum(o, "h", size.y);
}
void fit_item(Json *layout, Json *s, Json *o) {
    place_plan(layout, s, o, -1);
}
static void floor_view(Json *layout, Json *s, Json *o, Json *l, const char *set, int scale) {
    setstr(o, "kind", "plan");
    setstr(o, "levelId", id(l));
    setstr(o, "layerSetId", find_id(get(plan(), "layerSets"), set) ? set : text(plan(), "activeLayerSet"));
    char title[256];
    plan_title(l, title);
    setstr(o, "title", title);
    setbool(o, "showTitle", true);
    place_plan(layout, s, o, scale);
}
Json *add_plan(Json *layout, Json *s) {
    Json *o =
        create(is(s, "id", MASTER_ID) ? layout : s, is(s, "id", MASTER_ID) ? "master" : "items", level_id());
    floor_view(layout, s, o, floor_data(), text(plan(), "activeLayerSet"), -1);
    return o;
}
static const char *space_after(const char *s);
static void sheet_number(char out[40], const char *number, int page) {
    const char *p = space_after(number);
    size_t letters = strspn(p, "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz");
    const char *next = space_after(p + letters);
    if (*next == '-')
        next = space_after(next + 1);
    if (!letters || !isdigit((unsigned char)*next)) {
        p = "A";
        letters = 1;
    }
    int n = (int)fmin((double)letters, 24);
    for (int i = 0; i < n; i++)
        out[i] = (char)toupper((unsigned char)p[i]);
    snprintf(out + n, 40 - n, "-%d", page);
}
void renumber(Json *sheets) {
    EACH (sheets, i) {
        Json *s = at(sheets, i);
        if (flag(s, "customNumber"))
            continue;
        char n[40];
        sheet_number(n, text(s, "number"), i + 1);
        setstr(s, "number", n);
    }
}
Json *new_sheet(Json *layout, bool with_plan) {
    Json *d = get(layout, "defaults"), *s = create(layout, "sheets", NULL);
    setstr(s, "paper", *text(d, "paper") ? text(d, "paper") : "arch-d");
    setstr(s, "orientation", is(d, "orientation", "portrait") ? "portrait" : "landscape");
    setstr(s, "name", with_plan ? text(floor_data(), "name") : "Sheet");
    put(s, "items", node(ARRAY));
    renumber(get(layout, "sheets"));
    if (with_plan)
        add_plan(layout, s);
    return s;
}

static bool valid_paper(Json *sheet) {
    for (int i = 0; i < COUNT(paper); i++)
        if (is(sheet, "paper", paper[i].id))
            return true;
    return false;
}
static void new_key(Json *o) {
    Json *holder = node(OBJECT);
    setstr(o, "id", id(create(holder, "items", NULL)));
    drop(holder);
}
static Json *container(Json *o, const char *field, Kind kind) {
    Json *r = get(o, field);
    if (!r || r->kind != kind)
        r = put(o, field, node(kind));
    return r;
}
static bool standard_number(const char *s) {
    while (isspace((unsigned char)*s))
        s++;
    if (!isalpha((unsigned char)*s))
        return false;
    while (isalpha((unsigned char)*s))
        s++;
    while (isspace((unsigned char)*s))
        s++;
    if (*s++ != '-')
        return false;
    while (isspace((unsigned char)*s))
        s++;
    if (!isdigit((unsigned char)*s))
        return false;
    while (isdigit((unsigned char)*s))
        s++;
    while (isspace((unsigned char)*s))
        s++;
    return !*s;
}
static void paper_defaults(Json *s, Json *d) {
    if (!valid_paper(s))
        setstr(s, "paper", valid_paper(d) ? text(d, "paper") : "arch-d");
    if (!is(s, "orientation", "portrait") && !is(s, "orientation", "landscape"))
        setstr(s, "orientation", is(d, "orientation", "portrait") ? "portrait" : "landscape");
}
bool two_point_item(Json *o) {
    return is(o, "kind", "line") || is(o, "kind", "dim");
}
static Json *overview_pose(Json *p, bool rear);
static bool known_item(Json *o) {
    static const char *kinds[] = {"plan", "view3d", "elevation", "schedule", "text",    "image", "line",
                                  "rect", "circle", "cloud",     "dim",      "callout", "table"};
    for (int i = 0; i < COUNT(kinds); i++)
        if (is(o, "kind", kinds[i]))
            return true;
    return false;
}
static void clean_items(Json *p, Json *a, Json *ids, Json *used, bool loading) {
    for (int i = count(a) - 1; i >= 0; i--) {
        Json *o = at(a, i);
        if (o->kind != OBJECT || !known_item(o)) {
            remove_at(a, i);
            continue;
        }
        if (!*id(o) || get(ids, id(o)))
            new_key(o);
        setbool(ids, id(o), true);
        if (*text(o, "imageId") && (is(o, "kind", "image") || is(o, "kind", "view3d")))
            setbool(used, text(o, "imageId"), true);
        const bool line = two_point_item(o);
        setnum(o, "x", clamp(number(o, "x", 1), -5000, 5000));
        setnum(o, "y", clamp(number(o, "y", 1), -5000, 5000));
        setnum(o, "w", clamp(number(o, "w", 4), line ? -5000 : .05, 5000));
        setnum(o, "h", clamp(number(o, "h", 3), line ? -5000 : .05, 5000));
        if (!loading)
            continue;
        if (is(o, "kind", "plan")) {
            if (!*text(o, "levelId"))
                setstr(o, "levelId", id(at(get(p, "levels"), 0)));
            if (!get(o, "layerSetId") && *text(p, "activeLayerSet"))
                setstr(o, "layerSetId", text(p, "activeLayerSet"));
        }
        if (is(o, "kind", "plan") || is(o, "kind", "elevation"))
            setstr(o, "scale", scales[scale_index(o)].name);
        if (is(o, "kind", "elevation") && !is(o, "side", "front") && !is(o, "side", "back") &&
            !is(o, "side", "left") && !is(o, "side", "right") && !*text(o, "cameraId"))
            setstr(o, "side", "front");
        if (is(o, "kind", "view3d") && !*text(o, "cameraId") && !get(o, "pose") && !*text(o, "imageId"))
            put(o, "pose", overview_pose(p, false));
        if (is(o, "kind", "callout") && !is(o, "shape", "split") && !is(o, "shape", "box") &&
            !is(o, "shape", "hexagon") && !is(o, "shape", "circle"))
            setstr(o, "shape", "circle");
        if (is(o, "kind", "table") && !is(o, "table", "revisions"))
            setstr(o, "table", "pages");
        if (is(o, "kind", "dim") || is(o, "kind", "schedule") || is(o, "kind", "table") ||
            is(o, "kind", "text") || is(o, "kind", "callout"))
            setnum(o, "fontSize",
                   clamp(number(o, "fontSize", is(o, "kind", "text") || is(o, "kind", "callout") ? 10 : 8), 2,
                         144));
        if (is(o, "kind", "line") || is(o, "kind", "circle") || is(o, "kind", "rect") ||
            is(o, "kind", "cloud") || is(o, "kind", "callout")) {
            setnum(o, "weight", clamp(number(o, "weight", .35), .05, 4));
            if (!*text(o, "color"))
                setstr(o, "color", "#000000");
        }
        if (is(o, "kind", "schedule") && !*text(o, "scheduleId"))
            setstr(o, "scheduleId", "room-schedule");
        if (is(o, "kind", "dim") && !get(o, "offset"))
            setnum(o, "offset", .375);
        if (is(o, "kind", "table") || is(o, "kind", "schedule") || is(o, "kind", "plan") ||
            is(o, "kind", "view3d") || is(o, "kind", "elevation"))
            if (!get(o, "showTitle"))
                setbool(o, "showTitle", true);
    }
}
static void clean_layout(Json *p, Json *layout, Json *images, bool loading) {
    Json *d = container(layout, "defaults", OBJECT), *a = container(layout, "sheets", ARRAY);
    Json *master = container(layout, "master", ARRAY), *revs = container(layout, "revisions", ARRAY);
    container(layout, "titleBlock", OBJECT);
    paper_defaults(d, NULL);
    if (!is(d, "strip", "none") && !is(d, "strip", "right") && !is(d, "strip", "bottom") &&
        !is(d, "strip", "auto"))
        setstr(d, "strip", "auto");
    setnum(d, "margin", clamp(number(d, "margin", .5), .1, 2));
    Json *ids = node(OBJECT), *used = node(OBJECT);
    setbool(ids, MASTER_ID, true);
    clean_items(p, master, ids, used, loading);
    for (int i = 0; i < count(a);) {
        Json *s = at(a, i);
        if (s->kind != OBJECT) {
            remove_at(a, i);
            continue;
        }
        if (!*id(s) || get(ids, id(s)))
            new_key(s);
        setbool(ids, id(s), true);
        if (!*text(s, "name"))
            setstr(s, "name", "Sheet");
        if (loading && !get(s, "customNumber") && *text(s, "number") && !standard_number(text(s, "number")))
            setbool(s, "customNumber", true);
        if (!*text(s, "number"))
            unset(s, "customNumber");
        paper_defaults(s, d);
        clean_items(p, container(s, "items", ARRAY), ids, used, loading);
        i++;
    }
    renumber(a);
    for (int i = count(revs) - 1; i >= 0; i--) {
        Json *r = at(revs, i);
        if (r->kind != OBJECT || (*text(r, "sheetId") && !find_id(a, text(r, "sheetId")))) {
            remove_at(revs, i);
            continue;
        }
        if (!*id(r) || get(ids, id(r)))
            new_key(r);
        setbool(ids, id(r), true);
    }
    if (images && images->kind == OBJECT)
        for (int i = count(images) - 1; i >= 0; i--) {
            Json *entry = at(images, i);
            if (!flag(used, entry->key) || entry->kind != STRING)
                remove_at(images, i);
        }
    drop(used);
    drop(ids);
}
static void print_layers(Json *p);
void normalize_layout(Json *p, bool loading) {
    if (loading)
        print_layers(p);
    Json *layout = get(p, "layout");
    if (!layout || layout->kind != OBJECT)
        return;
    clean_layout(p, layout, get(p, "layoutImages"), loading);
}
Json *layout_draft(Json *p) {
    Json *original = get(p, "layout");
    if (original && original->kind != OBJECT)
        return NULL;
    Json *layout = original ? copy(original) : node(OBJECT);
    clean_layout(p, layout, NULL, true);
    return layout;
}
bool apply_layout(Json *p, Json *layout) {
    if (!layout || layout->kind != OBJECT || count(get(layout, "sheets")) > MAX_SHEETS)
        return false;
    Json *images = get(p, "layoutImages"), *extra = get(layout, "_pictures");
    if (count(extra)) {
        images = container(p, "layoutImages", OBJECT);
        EACH (extra, i) {
            Json *v0 = at(extra, i);
            setstr(images, v0->key, str(v0));
        }
    }
    if (flag(layout, "_printLayers"))
        print_layers(p);
    unset(layout, "_printLayers");
    unset(layout, "_pictures");
    put(p, "layout", layout);
    normalize_layout(p, false);
    return true;
}
Json *sheet_items(Json *layout, Json *s) {
    return is(s, "id", MASTER_ID) ? get(layout, "master") : get(s, "items");
}
Json *layout_page_zero(Json *layout) {
    Json *s = node(OBJECT);
    setstr(s, "id", MASTER_ID);
    setstr(s, "number", "0");
    setstr(s, "name", "Page Template");
    setbool(s, "noMaster", true);
    paper_defaults(s, get(layout, "defaults"));
    return s;
}
bool exchange_sheet(Json *layout, int index, int dest) {
    Json *a = get(layout, "sheets"), *move = at(a, index);
    if (!move || !at(a, dest) || dest == index)
        return false;
    if (index < dest)
        memmove(a->child + index, a->child + index + 1, (size_t)(dest - index) * sizeof(Json *));
    else
        memmove(a->child + dest + 1, a->child + dest, (size_t)(index - dest) * sizeof(Json *));
    a->child[dest] = move;
    renumber(a);
    return true;
}
Json *insert_sheet(Json *layout, int at0, Json *source, bool duplicate) {
    Json *a = ensure(layout, "sheets", ARRAY);
    if (!a || count(a) >= MAX_SHEETS || at0 < 0 || at0 > count(a) || (duplicate && !source))
        return NULL;
    Json *s = new_sheet(layout, false);
    if (source) {
        setstr(s, "paper", text(source, "paper"));
        setstr(s, "orientation", text(source, "orientation"));
        setstr(s, "number", text(source, "number"));
    }
    if (duplicate) {
        char name[1024];
        format_utf8(name, sizeof name, "%.1000s (copy)", text(source, "name"));
        setstr(s, "name", name);
        if (get(source, "description"))
            setstr(s, "description", text(source, "description"));
        if (get(source, "inTable"))
            setbool(s, "inTable", flag(source, "inTable"));
        if (flag(source, "noMaster"))
            setbool(s, "noMaster", true);
        Json *items = put(s, "items", copy(sheet_items(layout, source)));
        EACH (items, i)
            new_key(at(items, i));
    }
    if (at0 != count(a) - 1)
        exchange_sheet(layout, count(a) - 1, at0);
    else
        renumber(a);
    return s;
}
bool delete_sheet(Json *layout, int index) {
    Json *a = get(layout, "sheets"), *s = at(a, index), *revs = get(layout, "revisions");
    if (!s)
        return false;
    for (int k = count(revs) - 1; k >= 0; k--)
        if (is(at(revs, k), "sheetId", id(s)))
            remove_at(revs, k);
    remove_at(a, index);
    renumber(a);
    return true;
}
static const char *space_after(const char *s) {
    while (isspace((unsigned char)*s))
        s++;
    return s;
}
int page_range(const char *s, int pages, int out[MAX_SHEETS]) {
    if (!s || pages < 1 || pages > MAX_SHEETS || !out)
        return 0;
    bool seen[MAX_SHEETS] = {0};
    int n = 0;
    for (;;) {
        s = space_after(s);
        if (!*s)
            return n;
        if (*s == ',' || *s == ';') {
            s++;
            continue;
        }
        if (!isdigit((unsigned char)*s))
            return 0;
        char *end;
        long a = strtol(s, &end, 10), b = a;
        s = space_after(end);
        if (*s == '-' || !_strnicmp(s, "to", 2) || !strncmp(s, "\xe2\x80\x93", 3)) {
            s = space_after(s + (*s == '-' ? 1 : *s == 't' || *s == 'T' ? 2 : 3));
            if (!isdigit((unsigned char)*s))
                return 0;
            b = strtol(s, &end, 10);
            s = space_after(end);
        }
        if (*s && *s != ',' && *s != ';')
            return 0;
        if (a > b) {
            long t = a;
            a = b;
            b = t;
        }
        if (a < 1)
            a = 1;
        if (b > pages)
            b = pages;
        for (long k = a; k <= b; k++)
            if (!seen[k - 1]) {
                seen[k - 1] = true;
                out[n++] = (int)(k - 1);
            }
    }
}

int output_pages(Json *sheets, int page, Json *choice, int out[MAX_SHEETS]) {
    if (!out || count(sheets) > MAX_SHEETS)
        return 0;
    if (is(choice, "mode", "page")) {
        if (!at(sheets, page))
            return 0;
        out[0] = page;
        return 1;
    }
    if (is(choice, "mode", "range") || (!get(choice, "mode") && *text(choice, "range")))
        return page_range(text(choice, "range"), count(sheets), out);
    int n = 0;
    EACH (sheets, i)
        if (count(get(at(sheets, i), "items")))
            out[n++] = i;
    return n;
}

const char *item_layer(Json *o) {
    const char *k = text(o, "kind");
    if (SAME(k, "plan") || SAME(k, "view3d") || SAME(k, "elevation"))
        return "views";
    if (SAME(k, "schedule") || SAME(k, "table"))
        return "schedules";
    if (SAME(k, "text") || SAME(k, "callout"))
        return "text";
    if (SAME(k, "dim"))
        return "dims";
    return SAME(k, "image") ? "pictures" : "cad";
}
bool sheet_hidden(Json *layout, Json *o) {
    const char *layer = item_layer(o);
    Json *a = get(layout, "hidden");
    EACH (a, i)
        if (SAME(str(at(a, i)), layer))
            return true;
    return false;
}
const char *sheet_item_name(Json *o) {
    static const char *const labels[][2] = {{"plan", "Plan View"},
                                            {"view3d", "3D View"},
                                            {"elevation", "Elevation View"},
                                            {"schedule", "Schedule"},
                                            {"text", "Text"},
                                            {"image", "Picture"},
                                            {"line", "Line"},
                                            {"rect", "Box"},
                                            {"circle", "Circle"},
                                            {"cloud", "Revision Cloud"},
                                            {"dim", "Dimension"},
                                            {"callout", "Callout"},
                                            {"table", "Layout Table"}};
    for (int i = 0; i < COUNT(labels); i++)
        if (is(o, "kind", labels[i][0]))
            return labels[i][1];
    return text(o, "kind");
}
static Json *create_item(Json *layout, Json *s, const char *kind) {
    if (!s || count(sheet_items(layout, s)) >= MAX_SHEET_ITEMS)
        return NULL;
    bool master = is(s, "id", MASTER_ID);
    Json *o = create(master ? layout : s, master ? "master" : "items", NULL);
    setstr(o, "kind", kind);
    return o;
}
V sheet_point(V pos, bool snap) {
    return snap ? v(round(pos.x / SHEET_GRID) * SHEET_GRID, round(pos.y / SHEET_GRID) * SHEET_GRID) : pos;
}
static V span(Json *o) {
    return v(num(o, "w"), num(o, "h"));
}
static void set_span(Json *o, V d) {
    setnum(o, "w", d.x);
    setnum(o, "h", d.y);
}
static void set_box(Json *o, V a, V b) {
    setxy(o, v(fmin(a.x, b.x), fmin(a.y, b.y)));
    set_span(o, v(fmax(.05, fabs(b.x - a.x)), fmax(.05, fabs(b.y - a.y))));
}
static V dimension_shift(Json *o) {
    return mul(perp(unit(span(o))), -number(o, "offset", .375));
}
Bounds sheet_bounds(Json *layout, Json *s, Json *o) {
    Bounds b = {0};
    if (!o)
        return b;
    V pos = xy(o), size = span(o);
    if (is(o, "kind", "text"))
        size.y = sheet_text(NULL, layout, s, o);
    if (is(o, "kind", "schedule"))
        size = schedule_dimensions(schedule_content(plan(), o), o, true);
    if (is(o, "kind", "table")) {
        Json *t = layout_table(layout, s, o);
        size = schedule_dimensions(t, o, true);
        drop(t);
    }
    include(&b, pos);
    include(&b, add(pos, size));
    if (is(o, "kind", "dim")) {
        V shift = dimension_shift(o);
        include(&b, add(pos, shift));
        include(&b, add(add(pos, size), shift));
    }
    return b;
}
int sheet_hit(Json *layout, Json *s, V pos, double tolerance) {
    Json *items = sheet_items(layout, s);
    for (int i = count(items) - 1; i >= 0; i--) {
        Json *o = at(items, i);
        if (sheet_hidden(layout, o))
            continue;
        double hit = tolerance;
        Bounds b = sheet_bounds(layout, s, o);
        if (pos.x < b.lo.x - tolerance || pos.x > b.hi.x + tolerance || pos.y < b.lo.y - tolerance ||
            pos.y > b.hi.y + tolerance)
            continue;
        if (two_point_item(o)) {
            V a = xy(o), z = add(a, span(o));
            if (is(o, "kind", "dim")) {
                V shift = dimension_shift(o);
                if (dist(pos, closest(pos, a, add(a, shift))) <= tolerance ||
                    dist(pos, closest(pos, z, add(z, shift))) <= tolerance)
                    return i;
                a = add(a, shift);
                z = add(z, shift);
                hit = fmax(tolerance, num(o, "fontSize") / 72);
            }
            if (dist(pos, closest(pos, a, z)) <= hit)
                return i;
        } else if (is(o, "kind", "circle") || is(o, "kind", "cloud") || is(o, "kind", "rect")) {
            bool solid = *text(o, "fill") != 0;
            if (is(o, "kind", "circle")) {
                V center = mul(add(b.lo, b.hi), .5), radius = sub(b.hi, center), d = sub(pos, center);
                double r = hypot(d.x / fmax(.001, radius.x), d.y / fmax(.001, radius.y));
                if ((solid && r < 1) || fabs(r - 1) * fmin(radius.x, radius.y) <= tolerance)
                    return i;
            } else if (solid || fmin(fmin(pos.x - b.lo.x, b.hi.x - pos.x),
                                     fmin(pos.y - b.lo.y, b.hi.y - pos.y)) <= tolerance)
                return i;
        } else
            return i;
    }
    return -1;
}
Json *draw_sheet_item(Json *layout, Json *s, int cmd, V from, V to) {
    static const char *const kinds[] = {"text", "callout", "dim",   "line",  "line",
                                        "rect", "circle",  "cloud", "table", "table"};
    if (cmd < LY_TEXT || cmd > LY_REVISIONS)
        return NULL;
    Json *o = create_item(layout, s, kinds[cmd - LY_TEXT]);
    if (!o)
        return NULL;
    setxy(o, from);
    bool tiny = dist(from, to) < .1;
    if (cmd == LY_TEXT) {
        set_span(o, v(3, .5));
        setstr(o, "text", "Text");
        setnum(o, "fontSize", 12);
        setstr(o, "align", "left");
    } else if (cmd == LY_CALLOUT) {
        set_span(o, v(.625, .625));
        setstr(o, "shape", "split");
        setstr(o, "text", "1");
        setstr(o, "sub", text(s, "number"));
        setnum(o, "fontSize", 10);
        setnum(o, "weight", .35);
        setxy(o, sub(from, mul(span(o), .5)));
    } else if (cmd == LY_PAGES || cmd == LY_REVISIONS) {
        setstr(o, "table", cmd == LY_PAGES ? "pages" : "revisions");
        setnum(o, "fontSize", 9);
        setbool(o, "showTitle", true);
        setnum(o, "w", 6);
        Json *t = layout_table(layout, s, o);
        setnum(o, "h", schedule_dimensions(t, o, true).y);
        drop(t);
    } else {
        if (two_point_item(o))
            set_span(o, tiny ? v(2, 0) : sub(to, from));
        else
            set_box(o, from, tiny ? add(from, cmd == LY_CIRCLE ? v(1, 1) : v(2, 1.25)) : to);
        if (cmd == LY_DIM) {
            setnum(o, "offset", .375);
            setnum(o, "fontSize", 9);
            setstr(o, "measure", "auto");
        } else {
            setnum(o, "weight", .35);
            setstr(o, "color", cmd == LY_CLOUD ? "#c62828" : "#000000");
            if (cmd == LY_ARROW)
                setbool(o, "arrowEnd", true);
        }
    }
    return o;
}
void resize_sheet_item(Json *o, Json *original, int handle, V to, bool aspect) {
    V pos = xy(original), size = span(original), end = add(pos, size);
    if (two_point_item(original)) {
        if (handle == 2 && is(o, "kind", "dim"))
            setnum(o, "offset", -dot(sub(to, pos), perp(unit(size))));
        else if (handle == 0) {
            setxy(o, to);
            set_span(o, sub(end, to));
        } else
            set_span(o, sub(to, pos));
        return;
    }
    bool west = handle == 0 || handle == 3 || handle == 7, north = handle == 0 || handle == 1 || handle == 4;
    bool x = handle != 4 && handle != 6, y = handle != 5 && handle != 7;
    if (is(original, "kind", "schedule")) {
        Json *table = schedule_content(plan(), original);
        V before = schedule_dimensions(table, original, true);
        int columns = schedule_columns(table, original);
        if (handle == 6) {
            double wrap = fmax(.75, to.y - pos.y);
            if (wrap >= number(original, "wrap", before.y - .06) + .01)
                unset(o, "wrap");
            else
                setnum(o, "wrap", wrap);
        } else if (x) {
            double total = west ? pos.x + before.x - to.x : to.x - pos.x;
            setnum(o, "w", fmax(.5, (total - .25 * (columns - 1)) / columns));
            if (west)
                setnum(o, "x", pos.x + before.x - schedule_dimensions(table, o, true).x);
        }
        setnum(o, "h", schedule_dimensions(table, o, true).y);
        return;
    }
    if (is(original, "kind", "text") || is(original, "kind", "table")) {
        if (x) {
            double width = fmax(.25, west ? end.x - to.x : to.x - pos.x);
            setnum(o, "w", width);
            if (west)
                setnum(o, "x", end.x - width);
        }
        return;
    }
    V fixed = v(west ? end.x : pos.x, north ? end.y : pos.y);
    if (!x)
        to.x = end.x;
    if (!y)
        to.y = end.y;
    if (x && y && aspect && size.x > 0 && size.y > 0) {
        double ratio = size.x / size.y;
        if (fabs(to.x - fixed.x) > fabs(to.y - fixed.y) * ratio)
            to.y = fixed.y + copysign(fabs(to.x - fixed.x) / ratio, to.y - fixed.y);
        else
            to.x = fixed.x + copysign(fabs(to.y - fixed.y) * ratio, to.x - fixed.x);
    }
    set_box(o, fixed, to);
    if (is(o, "kind", "plan") || is(o, "kind", "elevation")) {
        V center = add(xy(o), mul(span(o), .5)),
          shift = mul(sub(center, add(pos, mul(size, .5))), scales[scale_index(original)].divisor);
        setnum(o, "cx", num(original, "cx") + shift.x);
        setnum(o, "cy", num(original, "cy") + (is(o, "kind", "elevation") ? -shift.y : shift.y));
    }
}
void sheet_dimension(Json *layout, Json *s, Json *o, char out[64]) {
    double divisor = 1, len = length(span(o));
    const char *measure = text(o, "measure");
    if (!*measure || SAME(measure, "auto")) {
        V pos = add(xy(o), mul(span(o), .5));
        double best = 1.000001;
        Json *items = sheet_items(layout, s);
        for (int i = count(items) - 1; i >= 0; i--) {
            Json *a = at(items, i);
            if (!is(a, "kind", "plan") && !is(a, "kind", "elevation"))
                continue;
            V p = xy(a), end = add(p, span(a));
            double d = dist(pos, v(clamp(pos.x, p.x, end.x), clamp(pos.y, p.y, end.y)));
            if (d < best) {
                best = d;
                divisor = scales[scale_index(a)].divisor;
            }
            if (!d)
                break;
        }
    } else if (!SAME(measure, "page"))
        for (int i = 0; i < COUNT(scales); i++)
            if (SAME(scales[i].name, measure))
                divisor = scales[i].divisor;
    if (divisor == 1)
        format_length(out, len, INCHES, 16);
    else
        plan_length(out, len * divisor, plan());
}
Json *layout_table(Json *layout, Json *s, Json *o) {
    bool rev = is(o, "table", "revisions");
    const char *const page_keys[] = {"number", "name", "description"}, *const rev_keys[] = {"number", "date",
                                                                                            "description",
                                                                                            "by"};
    const char *const page_labels[] = {"Page", "Title", "Description"}, *const rev_labels[] = {"Rev.", "Date",
                                                                                               "Description",
                                                                                               "By"};
    int n = rev ? COUNT(rev_keys) : COUNT(page_keys);
    Json *t = node(OBJECT), *cols = put(t, "columns", node(ARRAY)), *rows = put(t, "rows", node(ARRAY));
    setstr(t, "title", rev ? "Revisions" : "Index of Sheets");
    for (int i = 0; i < n; i++) {
        Json *c = push(cols, node(OBJECT));
        setstr(c, "label", rev ? rev_labels[i] : page_labels[i]);
        setstr(c, "key", rev ? rev_keys[i] : page_keys[i]);
        setstr(c, "align", i == 0 || (rev && i == 3) ? "center" : "left");
    }
    Json *a = get(layout, rev ? "revisions" : "sheets");
    EACH (a, i) {
        Json *r = at(a, i);
        if (rev ? (*text(r, "sheetId") && !is(r, "sheetId", id(s))) : !option(r, "inTable", true))
            continue;
        Json *line = push(rows, node(ARRAY));
        for (int j = 0; j < n; j++)
            push(line, string_value(text(r, rev ? rev_keys[j] : page_keys[j])));
    }
    return t;
}

Json *drawing_setup(Json *p) {
    Json *stored = get(p, "drawingSheet");
    Json *a = stored && stored->kind == OBJECT ? copy(stored) : node(OBJECT);
    bool metric = units(p) >= MM;
    if (!valid_paper(a))
        setstr(a, "paper", metric ? "a3" : "tabloid");
    if (!is(a, "orientation", "portrait"))
        setstr(a, "orientation", "landscape");
    if (!is(a, "scale", scales[scale_index(a)].name))
        setstr(a, "scale", metric ? "1:50" : "1/4");
    if (!get(a, "titleBlock"))
        setbool(a, "titleBlock", true);
    return a;
}
static V outline_center(Json *p, const char *level) {
    Json *a = get(p, "walls");
    Bounds b = {0};
    for (int pass = 0; pass < 2 && !b.valid; pass++)
        EACH (a, i) {
            Json *w = at(a, i);
            if (!pass && !is(w, "levelId", level))
                continue;
            include(&b, pt(w, "a"));
            include(&b, pt(w, "b"));
        }
    return b.valid ? mul(add(b.lo, b.hi), .5) : v(0, 0);
}
static Json *print_defaults(Json *p, Json *setup) {
    Json *layout = node(OBJECT), *d = put(layout, "defaults", node(OBJECT)), *base = get(p, "layout");
    merge_fields(d, get(base, "defaults"));
    setstr(d, "paper", text(setup, "paper"));
    setstr(d, "orientation", text(setup, "orientation"));
    if (!flag(setup, "titleBlock")) {
        setstr(d, "strip", "none");
        setbool(d, "border", false);
    } else {
        if (get(base, "titleBlock"))
            put(layout, "titleBlock", copy(get(base, "titleBlock")));
        if (get(base, "master"))
            put(layout, "master", copy(get(base, "master")));
    }
    return layout;
}
bool drawing_outline(Json *p, const char *level, Bounds *outside, Bounds *printable, char label[128]) {
    if (!find_id(get(p, "levels"), level))
        return false;
    Json *setup = drawing_setup(p), *layout = print_defaults(p, setup);
    PaperFrame b = sheet_frame(layout, setup);
    double scale = scales[scale_index(setup)].divisor;
    V center = outline_center(p, level), half = mul(v(b.w, b.h), .5 * scale);
    *outside = (Bounds){sub(center, half), add(center, half), true};
    double margin = b.m + b.pad;
    *printable = (Bounds){add(outside->lo, mul(v(margin, margin), scale)),
                          sub(outside->hi, mul(v(margin + b.right, margin + b.bottom), scale)), true};
    snprintf(label, 128, "Drawing sheet  %s  %s  %s%s", text(setup, "paper"), text(setup, "orientation"),
             text(setup, "scale"), scale_index(setup) < 9 ? "\" = 1'-0\"" : "");
    drop(setup);
    drop(layout);
    return true;
}
Json *quick_page(Json *p, Json *setup, bool fit) {
    Json *layout = print_defaults(p, setup), *s = new_sheet(layout, false);
    Json *level = find_id(get(p, "levels"), text(setup, "levelId"));
    if (!level)
        level = floor_data();
    Json *o = create(s, "items", id(level));
    setstr(o, "kind", "plan");
    setstr(s, "name", text(level, "name"));
    setstr(o, "title", text(s, "name"));
    setstr(o, "layerSetId", *text(setup, "layerSetId") ? text(setup, "layerSetId") : text(p, "activeLayerSet"));
    setbool(o, "showTitle", false);
    setbool(o, "mono", flag(setup, "mono"));
    fit_item(layout, s, o);
    if (!fit) {
        PaperFrame b = sheet_frame(layout, s);
        V center = outline_center(p, id(level));
        double scale = scales[scale_index(setup)].divisor;
        setstr(o, "scale", scales[scale_index(setup)].name);
        setnum(o, "cx", center.x - b.right * scale * .5);
        setnum(o, "cy", center.y - b.bottom * scale * .5);
    }
    return layout;
}
bool scale_fits(Json *p, Json *setup) {
    Json *layout = print_defaults(p, setup);
    V space = floor_space(sheet_frame(layout, setup), true), size = floor_box(sheet_plan_extent(setup));
    drop(layout);
    double scale = scales[scale_index(setup)].divisor;
    return size.x / scale <= space.x - .6 && size.y / scale <= space.y - .6;
}
Json *quick_sheets(Json *p, Json *setup) {
    Json *levels = get(p, "levels"), *walls = get(p, "walls");
    Json *order[MAX_SHEETS], *first = NULL;
    int n = 0;
    if (is(setup, "levelId", "*")) {
        for (int pass = 0; pass < 2; pass++) {
            EACH (levels, i) {
                Json *l = at(levels, i);
                if (is(l, "kind", "floor") != (pass == 0))
                    continue;
                if (!first)
                    first = l;
                EACH (walls, j)
                    if (is(at(walls, j), "levelId", id(l))) {
                        if (n >= MAX_SHEETS)
                            return NULL;
                        order[n++] = l;
                        break;
                    }
            }
        }
        if (!n && first)
            order[n++] = first;
    } else {
        Json *l = find_id(levels, text(setup, "levelId"));
        if (!l && !*text(setup, "levelId"))
            l = floor_data();
        if (l)
            order[n++] = l;
    }
    if (!n)
        return NULL;
    Json *layout = print_defaults(p, setup);
    int scale = is(setup, "scale", "auto") ? -1 : scale_index(setup);
    for (int i = 0; i < n; i++) {
        Json *l = order[i], *s = new_sheet(layout, false), *o = create(s, "items", id(l));
        floor_view(layout, s, o, l, text(setup, "layerSetId"), scale);
        setstr(s, "name", text(o, "title"));
    }
    return layout;
}
static Json *image_storage(Json *layout, const char *key) {
    Json *value = get(get(layout, "_pictures"), key);
    return value ? value : get(get(plan(), "layoutImages"), key);
}
/* Store each distinct image once, even if the same image has been copied
   from another page or an undo restored it with a different key. */
static const char *store_picture(Json *added, const char *name, const char *data, const char *replacing) {
    Json *store = get(plan(), "layoutImages");
    if (!added || added->kind != OBJECT || !*data)
        return NULL;
    size_t total = strlen(data);
    int entries = 0;
    for (int pass = 0; pass < 2; pass++) {
        Json *a = pass ? added : store;
        EACH (a, i) {
            Json *r = at(a, i);
            if (r->key && SAME(data, str(r)))
                return r->key;
            if (replacing && r->key && SAME(r->key, replacing))
                continue;
            total += strlen(str(r));
            entries++;
        }
    }
    if (total > MAX_LAYOUT_IMAGES || entries >= MAX_LAYOUT_PICTURES)
        return NULL;
    char code[128];
    const char *key = name;
    for (int n = 1; get(store, key) || get(added, key); n++) {
        format_utf8(code, sizeof code, "pic-%.90s-%d", name, n);
        key = code;
    }
    return put(added, key, string_value(data))->key;
}
Json *copy_sheet_pictures(Json *layout, Json *items) {
    Json *pictures = node(OBJECT);
    size_t bytes = 0;
    EACH (items, i) {
        Json *item = at(items, i);
        const char *key = text(item, "imageId");
        if (!*key || get(pictures, key) || (!is(item, "kind", "image") && !is(item, "kind", "view3d")))
            continue;
        Json *data = image_storage(layout, key);
        bytes += strlen(str(data));
        if (!*str(data) || bytes > MAX_LAYOUT_IMAGES || count(pictures) >= MAX_LAYOUT_PICTURES) {
            drop(pictures);
            return NULL;
        }
        put(pictures, key, copy(data));
    }
    return pictures;
}
bool paste_sheet_pictures(Json *layout, Json *items, Json *pictures) {
    if (!count(pictures))
        return true;
    Json *extra = get(layout, "_pictures");
    Json *added = extra ? copy(extra) : node(OBJECT), *keys = node(OBJECT);
    EACH (pictures, i) {
        Json *data = at(pictures, i);
        const char *key = store_picture(added, data->key, str(data), NULL);
        if (!key) {
            drop(added);
            drop(keys);
            return false;
        }
        setstr(keys, data->key, key);
    }
    EACH (items, i) {
        Json *o = at(items, i);
        const char *key = text(keys, text(o, "imageId"));
        if (*key)
            setstr(o, "imageId", key);
    }
    drop(keys);
    if (count(added))
        put(layout, "_pictures", added);
    else
        drop(added);
    return true;
}
static const char *unused_picture(Json *layout, Json *o) {
    const char *key = text(o, "imageId");
    if (!*key)
        return NULL;
    Json *sheets = get(layout, "sheets");
    for (int j = -1; j < count(sheets); j++) {
        Json *items = j < 0 ? get(layout, "master") : get(at(sheets, j), "items");
        EACH (items, i) {
            Json *item = at(items, i);
            if (item != o && is(item, "imageId", key))
                return NULL;
        }
    }
    return key;
}
bool replace_layout_picture(Json *layout, Json *o, const wchar_t *path) {
    if (!is(o, "kind", "image"))
        return false;
    Json *image = node(OBJECT);
    if (!import_picture(path, image, 2048, NULL)) {
        drop(image);
        return false;
    }
    char code[128];
    format_utf8(code, sizeof code, "pic-%.100s-1", id(o));
    Json *added = ensure(layout, "_pictures", OBJECT);
    const char *previous = unused_picture(layout, o);
    const char *key = store_picture(added, code, text(image, "dataUrl"), previous);
    if (key && previous && !SAME(previous, key))
        unset(added, previous);
    if (added && !count(added))
        unset(layout, "_pictures");
    if (!key) {
        drop(image);
        return false;
    }
    setstr(o, "imageId", key);
    double w = num(image, "width"), h = num(image, "height");
    double k = get(o, "w") ? num(o, "w") / w : 4 / fmax(w, h);
    set_span(o, v(w * k, clamp(h * k, .05, 5000)));
    setstr(o, "title", text(image, "name"));
    drop(image);
    return true;
}
bool layout_picture(Json *layout, Json *s, const wchar_t *path, V at0) {
    Json *o = create_item(layout, s, "image");
    if (!o)
        return false;
    if (!replace_layout_picture(layout, o, path)) {
        Json *items = sheet_items(layout, s);
        remove_at(items, count(items) - 1);
        return false;
    }
    setxy(o, at0);
    return true;
}
const char *elevation_title(const char *side) {
    return SAME(side, "back")    ? "Rear Elevation"
           : SAME(side, "left")  ? "Left Elevation"
           : SAME(side, "right") ? "Right Elevation"
                                 : "Front Elevation";
}
void plan_title(Json *l, char buf[256]) {
    static const char *const ord[] = {"First", "Second",  "Third",  "Fourth", "Fifth",
                                      "Sixth", "Seventh", "Eighth", "Ninth",  "Tenth"};
    const char *name = space_after(text(l, "name"));
    if (!_strnicmp(name, "floor", 5) || !_strnicmp(name, "level", 5)) {
        const char *p = space_after(name + 5);
        if (isdigit((unsigned char)*p)) {
            char *end;
            long n = strtol(p, &end, 10);
            if (!*space_after(end)) {
                if (n >= 1 && n <= COUNT(ord))
                    snprintf(buf, 256, "%s Floor Plan", ord[n - 1]);
                else
                    snprintf(buf, 256, "Floor %ld Plan", n);
                return;
            }
        }
    }
    size_t n = strlen(name);
    while (n && isspace((unsigned char)name[n - 1]))
        n--;
    if (n > 240) {
        n = 240;
        while (n && (name[n] & 0xc0) == 0x80)
            n--;
    }
    if (!n) {
        strcpy(buf, "Floor Plan");
        return;
    }
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)name[i];
        buf[i] =
            (char)(i && (isalnum((unsigned char)name[i - 1]) || name[i - 1] == '_') ? tolower(c) : toupper(c));
    }
    buf[n] = 0;
    if (n < 4 || _stricmp(buf + n - 4, "plan"))
        strcat(buf, " Plan");
}
static Bounds content_area(Json *layout, Json *s) {
    PaperFrame b = sheet_frame(layout, s);
    double start = b.m + b.pad;
    return (Bounds){v(start, start), v(b.w - start - b.right, b.h - start - b.bottom), true};
}
static void fit_elevation(Json *o, Bounds box0, V size) {
    V c = box0.valid ? mul(add(box0.lo, box0.hi), .5) : v(0, 96);
    V extent = box0.valid ? sub(box0.hi, box0.lo) : v(480, 240);
    bool metric = units(plan()) >= MM;
    int best = metric ? 9 : 0;
    for (int i = best; i <= (metric ? 11 : 4); i++)
        if (extent.x <= (size.x - .5) * scales[i].divisor && extent.y <= (size.y - .5) * scales[i].divisor)
            best = i;
    setstr(o, "scale", scales[best].name);
    setnum(o, "cx", c.x);
    setnum(o, "cy", c.y);
}
void number_all(Json *a) {
    char prefix[40];
    sheet_number(prefix, text(at(a, 0), "number"), 1);
    EACH (a, i) {
        unset(at(a, i), "customNumber");
        setstr(at(a, i), "number", prefix);
    }
    renumber(a);
}
void refit_box(Json *o) {
    if (is(o, "kind", "elevation")) {
        fit_elevation(o, plot_extent(o), span(o));
        return;
    }
    if (!is(o, "kind", "plan"))
        return;
    Bounds b = sheet_plan_extent(o);
    V c = b.valid ? mul(add(b.lo, b.hi), .5) : v(0, 0);
    V size = b.valid ? sub(b.hi, b.lo) : v(600, 420);
    bool metric = scale_index(o) >= 9;
    int best = metric ? 9 : 0;
    for (int i = best; i <= (metric ? 12 : 8); i++)
        if (fmax(12, size.x) <= (num(o, "w") - .4) * scales[i].divisor &&
            fmax(12, size.y) <= (num(o, "h") - .4) * scales[i].divisor)
            best = i;
    setstr(o, "scale", scales[best].name);
    setnum(o, "cx", c.x);
    setnum(o, "cy", c.y);
}
static double label_space(Json *o) {
    return flag(o, "showTitle") &&
                   (is(o, "kind", "view3d") || is(o, "kind", "plan") || is(o, "kind", "elevation"))
               ? .4
               : 0;
}
void adjust_paper(Json *layout, Json *s) {
    Bounds area = content_area(layout, s);
    V size = sub(area.hi, area.lo);
    Json *items = sheet_items(layout, s);
    EACH (items, i) {
        Json *o = at(items, i);
        V dim = span(o);
        double h = size.y - label_space(o);
        if (!two_point_item(o) && (dim.x > size.x || dim.y > h)) {
            if (is(o, "kind", "image") || is(o, "kind", "view3d"))
                dim = mul(dim, fmin(size.x / fmax(dim.x, .05), h / fmax(dim.y, .05)));
            else {
                dim.x = fmin(size.x, dim.x);
                if (!is(o, "kind", "text") && !is(o, "kind", "table") && !is(o, "kind", "schedule"))
                    dim.y = fmin(h, dim.y);
            }
            set_span(o, dim);
            refit_box(o);
        }
        Bounds b = sheet_bounds(layout, s, o);
        V extent = sub(b.hi, b.lo);
        V corner = v(clamp(b.lo.x, area.lo.x, fmax(area.lo.x, area.hi.x - extent.x)),
                     clamp(b.lo.y, area.lo.y, fmax(area.lo.y, area.hi.y - extent.y - label_space(o))));
        setxy(o, add(xy(o), sub(corner, b.lo)));
    }
}
static int by_left(const void *a, const void *b) {
    double x = ((const Bounds *)a)->lo.x, y = ((const Bounds *)b)->lo.x;
    return (x > y) - (x < y);
}
/* Test the top and bottom edges of placed items. Sweeping rectangles in
   left-to-right order avoids a scan of every point on large drawing sheets. */
bool sheet_space(Json *layout, Json *s, Json *skip, V size, double gap, V *pos) {
    Json *items = sheet_items(layout, s);
    Bounds area = content_area(layout, s);
    if (size.x > area.hi.x - area.lo.x + 1e-6 || size.y > area.hi.y - area.lo.y + 1e-6)
        return false;
    Bounds *taken = resize(NULL, ((size_t)count(items) + 1) * sizeof *taken);
    int n = 0;
    EACH (items, i) {
        Json *it = at(items, i);
        if (it == skip || sheet_hidden(layout, it))
            continue;
        taken[n] = sheet_bounds(layout, s, it);
        taken[n].hi.y += label_space(it);
        n++;
    }
    qsort(taken, (size_t)n, sizeof *taken, by_left);
    bool found = false;
    for (int j = -1; j < n; j++) {
        V p = v(area.lo.x, j < 0 ? area.lo.y : taken[j].hi.y + gap);
        if (p.y + size.y > area.hi.y + 1e-6 || p.y < area.lo.y)
            continue;
        for (int k = 0; k < n; k++) {
            Bounds r = taken[k];
            if (r.lo.x >= p.x + size.x + gap - 1e-6)
                break;
            if (r.hi.x > p.x - gap + 1e-6 && r.lo.y < p.y + size.y + gap - 1e-6 && r.hi.y > p.y - gap + 1e-6)
                p.x = r.hi.x + gap;
        }
        if (p.x + size.x > area.hi.x + 1e-6)
            continue;
        bool first = !found || (p.x < pos->x - 1e-6 || (fabs(p.x - pos->x) <= 1e-6 && p.y < pos->y));
        if (first) {
            *pos = p;
            found = true;
        }
        if (found && pos->x <= area.lo.x + 1e-6 && pos->y <= area.lo.y + 1e-6)
            break;
    }
    free(taken);
    return found;
}
void free_position(Json *layout, Json *s, Json *o) {
    if (!o || count(sheet_items(layout, s)) < 2)
        return;
    double factors[] = {1, .75, .55, .4};
    for (int pass = 0; pass < (is(o, "kind", "view3d") || is(o, "kind", "image") ? 4 : 1); pass++) {
        V dim = mul(span(o), factors[pass]), size = add(dim, v(0, label_space(o))), p;
        if (sheet_space(layout, s, o, size, .12, &p)) {
            setxy(o, p);
            set_span(o, dim);
            return;
        }
    }
}
int sheet_grips(Json *layout, Json *s, Json *o, V out[8]) {
    if (!o || sheet_hidden(layout, o))
        return 0;
    if (two_point_item(o)) {
        out[0] = xy(o);
        out[1] = add(out[0], span(o));
        out[2] = add(mul(add(out[0], out[1]), .5), dimension_shift(o));
        return is(o, "kind", "dim") ? 3 : 2;
    }
    Bounds b = sheet_bounds(layout, s, o);
    out[0] = b.lo;
    out[1] = v(b.hi.x, b.lo.y);
    out[2] = b.hi;
    out[3] = v(b.lo.x, b.hi.y);
    for (int i = 0; i < 4; i++)
        out[4 + i] = mul(add(out[i], out[(i + 1) % 4]), .5);
    return 8;
}
/* Store a compact fallback with the link. The camera still owns its
   notes, image assets and render settings. */
void link_sheet_camera(Json *o, Json *source) {
    static const char *keys[] = {"kind", "view",    "position", "target",      "fov",
                                 "clip", "section", "levelId",  "showCeilings"};
    setstr(o, "cameraId", id(source));
    if (!get(source, "position") || !get(source, "target"))
        return;
    Json *pose = put(o, "pose", node(OBJECT));
    for (int i = 0; i < COUNT(keys); i++) {
        Json *value = get(source, keys[i]);
        if (value)
            put(pose, keys[i], copy(value));
    }
}
Json *sheet_view(Json *layout, Json *s, int cmd, Json *source, const char *side) {
    Json *o = create_item(layout, s, cmd == LY_PLAN ? "plan" : cmd == LY_ELEVATION ? "elevation" : "view3d");
    if (!o)
        return NULL;
    setbool(o, "showTitle", true);
    Bounds area = content_area(layout, s);
    V size = sub(area.hi, area.lo);
    size.y -= .4;
    setxy(o, area.lo);
    set_span(o, size);
    if (cmd == LY_PLAN) {
        Json *l = source ? source : floor_data();
        floor_view(layout, s, o, l, text(plan(), "activeLayerSet"), -1);
    } else if (cmd == LY_ELEVATION) {
        if (source) {
            link_sheet_camera(o, source);
            setstr(o, "title", text(source, "name"));
        } else {
            setstr(o, "side", side ? side : "front");
            setstr(o, "title", elevation_title(text(o, "side")));
        }
        fit_elevation(o, plot_extent(o), size);
    } else {
        setstr(o, "style", "image");
        setbool(o, "border", true);
        setstr(o, "title", source ? text(source, "name") : "3D View");
        if (source && *id(source))
            link_sheet_camera(o, source);
        else if (source)
            put(o, "pose", copy(source));
        else
            capture_camera(put(o, "pose", node(OBJECT)));
        double ratio = (double)app.width / fmax(1, app.height);
        if (ratio < .5 || ratio > 3)
            ratio = 1.5;
        V dim = v(fmin(size.x, size.y * ratio), fmin(size.y, size.x / ratio));
        setxy(o, add(area.lo, mul(sub(size, dim), .5)));
        set_span(o, dim);
    }
    return o;
}

V sheet_placement(Json *layout, Json *s, Json *o, V center, bool snap) {
    Bounds area = content_area(layout, s);
    V dim = span(o);
    V pos = sheet_point(sub(center, mul(dim, .5)), snap);
    V last = sub(area.hi, dim);
    last.y -= label_space(o);
    return v(clamp(pos.x, area.lo.x, fmax(area.lo.x, last.x)),
             clamp(pos.y, area.lo.y, fmax(area.lo.y, last.y)));
}
static bool static_picture(Json *layout, Json *o, Json *camera) {
    V dim = span(o);
    double factor = fmin(160, 3000. / fmax(dim.x, dim.y));
    int w = (int)fmax(1, round(dim.x * factor)), h = (int)fmax(1, round(dim.y * factor));
    Json *image = node(OBJECT);
    if (!camera_picture(image, camera, w, h)) {
        drop(image);
        return false;
    }
    char code[128];
    format_utf8(code, sizeof code, "pic-%.100s-1", id(o));
    Json *added = ensure(layout, "_pictures", OBJECT);
    const char *key = store_picture(added, code, text(image, "dataUrl"), NULL);
    drop(image);
    if (added && !count(added))
        unset(layout, "_pictures");
    if (!key)
        return false;
    setstr(o, "kind", "image");
    setstr(o, "imageId", key);
    unset(o, "style");
    unset(o, "pose");
    unset(o, "cameraId");
    unset(o, "showTitle");
    return true;
}
/* Send creates a drawing on the chosen page. A fixed camera picture is
   embedded once. A live camera keeps a compact link with a fallback pose. */
Json *send_sheet_view(Json *layout, Json *s, int cmd, Json *source, Json *options) {
    int scale = is(options, "scale", "auto") || !get(options, "scale") ? -1 : scale_index(options);
    const char *view = text(options, "view");
    if (cmd == LY_PLAN) {
        if (!source)
            return NULL;
        Json *o = create_item(layout, s, "plan");
        if (o)
            floor_view(layout, s, o, source, text(options, "layerSetId"), scale);
        return o;
    }
    if (cmd == LY_ELEVATION) {
        Json *o = sheet_view(layout, s, cmd, source, source ? NULL : view);
        if (!o)
            return NULL;
        if (scale >= 0)
            setstr(o, "scale", scales[scale].name);
        V dim = span(o), size = dim;
        if (source) {
            double h = clamp(number(source, "fov", 240), 24, 100000);
            V t = camera_xz(source, "target"), forward = sub(t, camera_xz(source, "position"));
            if (length(forward) > 1e-6) {
                setnum(o, "cx", dot(perp(unit(forward)), t));
                setnum(o, "cy", num(get(source, "target"), "y"));
            }
            size = mul(v(h * 1.6, h), 1 / scales[scale_index(o)].divisor);
        } else {
            Bounds box = plot_extent(o);
            if (box.valid)
                size = add(mul(sub(box.hi, box.lo), 1 / scales[scale_index(o)].divisor), v(.6, .6));
        }
        size = v(fmin(dim.x, size.x), fmin(dim.y, size.y));
        setxy(o, add(xy(o), mul(sub(dim, size), .5)));
        set_span(o, size);
        return o;
    }
    if (cmd != LY_3D)
        return NULL;
    Json *automatic = NULL;
    if (!source && (SAME(view, "front") || SAME(view, "rear"))) {
        bool rear = SAME(view, "rear");
        automatic = source = overview_pose(plan(), rear);
        setstr(source, "name", rear ? "Rear Perspective" : "Front Perspective");
    }
    Json *o = sheet_view(layout, s, LY_3D, source, NULL);
    if (o) {
        V dim = span(o), size = mul(dim, fmin(1., fmax(4. / fmax(dim.x, .05), .55)));
        setxy(o, add(xy(o), mul(sub(dim, size), .5)));
        set_span(o, size);
        if (is(options, "style", "picture")) {
            if (!static_picture(layout, o, source ? source : get(o, "pose"))) {
                Json *items = sheet_items(layout, s);
                remove_at(items, count(items) - 1);
                o = NULL;
            }
        } else if (is(options, "style", "lines"))
            setstr(o, "style", "lines");
        else if (is(options, "style", "always"))
            setbool(o, "always", true);
    }
    drop(automatic);
    return o;
}
static int level_plan_kind(Json *l) {
    Json *a = get(plan(), "walls");
    bool found = false;
    EACH (a, i) {
        Json *o = at(a, i);
        if (!is(o, "levelId", id(l)))
            continue;
        if (!is(o, "kind", "foundation"))
            return 1;
        found = true;
    }
    if (found)
        return 2;
    const char *groups[] = {"objects",     "cadShapes", "slabs", "stairs",    "dimensions",
                            "annotations", "decks",     "piers", "roofPlanes"};
    for (int i = 0; i < COUNT(groups); i++) {
        a = get(plan(), groups[i]);
        EACH (a, j)
            if (is(at(a, j), "levelId", id(l)))
                return 1;
    }
    return 0;
}
static bool room_for_sheet(Json *layout) {
    return count(get(layout, "sheets")) < MAX_SHEETS;
}
static bool default_plan_page(Json *layout, Json *l, const char *name, const char *layer) {
    if (!room_for_sheet(layout))
        return false;
    Json *s = new_sheet(layout, false), *o = create_item(layout, s, "plan");
    if (!o)
        return false;
    floor_view(layout, s, o, l, layer, -1);
    if (name)
        setstr(o, "title", name);
    setstr(s, "name", text(o, "title"));
    return true;
}
static bool default_elevations(Json *layout) {
    if (!room_for_sheet(layout))
        return false;
    Json *s = new_sheet(layout, false);
    setstr(s, "name", "Exterior Elevations");
    return sheet_elevations(layout, s, -1);
}
bool sheet_elevations(Json *layout, Json *s, int scale_index0) {
    Json *items = sheet_items(layout, s);
    int before = count(items);
    if (!s || !items || before > MAX_SHEET_ITEMS - 4 || scale_index0 >= COUNT(scales))
        return false;
    Bounds area = content_area(layout, s), boxes[4];
    V size = mul(sub(sub(area.hi, area.lo), v(.5, 1.3)), .5);
    const char *sides[] = {"front", "back", "left", "right"};
    double wh = 0, ht = 0;
    Json *views[4];
    for (int i = 0; i < 4; i++) {
        views[i] = sheet_view(layout, s, LY_ELEVATION, NULL, sides[i]);
        boxes[i] = plot_extent(views[i]);
        if (!boxes[i].valid) {
            while (count(items) > before)
                remove_at(items, count(items) - 1);
            return false;
        }
        V ext = sub(boxes[i].hi, boxes[i].lo);
        wh = fmax(wh, ext.x);
        ht = fmax(ht, ext.y);
    }
    for (int i = 0; i < 4; i++) {
        V c = mul(add(boxes[i].lo, boxes[i].hi), .5), half = v(wh * .5, ht * .5);
        fit_elevation(views[i], (Bounds){sub(c, half), add(c, half), true}, size);
        if (scale_index0 >= 0)
            setstr(views[i], "scale", scales[scale_index0].name);
        double scale = scales[scale_index(views[i])].divisor;
        V ext = add(mul(sub(boxes[i].hi, boxes[i].lo), 1 / scale), v(.5, .5));
        ext.x = fmin(ext.x, size.x);
        ext.y = fmin(ext.y, size.y);
        V pos = add(area.lo, v((i % 2) * (size.x + .5) + (size.x - ext.x) * .5,
                               (i / 2) * (size.y + .9) + size.y - ext.y));
        setxy(views[i], pos);
        set_span(views[i], ext);
    }
    return true;
}
static Json *overview_pose(Json *p, bool rear) {
    Bounds b = bounds(p, NULL);
    V center = mul(add(b.lo, b.hi), .5);
    double d = fmax(300, dist(b.lo, b.hi) * 1.1);
    Json *cam = node(OBJECT);
    setstr(cam, "kind", "perspective");
    setstr(cam, "view", "overview");
    setnum(cam, "fov", 49);
    camera_point(cam, "position", add(center, mul(v(-.5, .86), rear ? -d : d)), 72 + .5 * d);
    camera_point(cam, "target", center, 72);
    return cam;
}
static bool default_3d(Json *layout) {
    if (!room_for_sheet(layout))
        return false;
    Json *s = new_sheet(layout, false), *cams = get(plan(), "cameras"), *saved[4] = {0};
    setstr(s, "name", "3D Views");
    int n = 0;
    EACH (cams, i)
        if (is(at(cams, i), "kind", "perspective") && n < 4)
            saved[n++] = at(cams, i);
    if (!n)
        n = 2;
    int cols = n == 1 ? 1 : 2, rows = (n + cols - 1) / cols;
    Bounds area = content_area(layout, s);
    V avail = sub(area.hi, area.lo);
    double max_w = (avail.x - .5 * (cols - 1)) / cols, max_h = (avail.y - .5 * (rows - 1)) / rows - .4;
    V cell = v(fmin(max_w, max_h * 1.5), fmin(max_h, max_w / 1.5));
    V offset = mul(sub(avail, v(cell.x * cols + .5 * (cols - 1), (cell.y + .4) * rows + .5 * (rows - 1))), .5);
    for (int i = 0; i < n; i++) {
        Json *cam = saved[i] ? saved[i] : overview_pose(plan(), i == 1);
        Json *o = sheet_view(layout, s, LY_3D, cam, NULL);
        if (!saved[i]) {
            drop(cam);
            setstr(o, "title", i == 0 ? "Front Perspective" : "Rear Perspective");
        }
        setxy(o, add(add(area.lo, offset), v((i % cols) * (cell.x + .5), (i / cols) * (cell.y + .9))));
        set_span(o, cell);
    }
    return true;
}
static bool build_pages(Json *layout) {
    Json *p = plan(), *levels = get(p, "levels"), *objects = get(p, "objects"), *roofs = get(p, "roofPlanes");
    bool has_floor = false;
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (level_plan_kind(l) != 1)
            continue;
        if (!default_plan_page(layout, l, NULL, "floor-plan"))
            return false;
        has_floor = true;
    }
    if (!has_floor && !count(get(p, "walls")) && !default_plan_page(layout, floor_data(), NULL, "floor-plan"))
        return false;
    if (count(get(p, "walls")) && !default_elevations(layout))
        return false;
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (level_plan_kind(l) == 2 && !default_plan_page(layout, l, "Foundation Plan", "foundation-plan"))
            return false;
    }
    Json *top = NULL;
    EACH (levels, i)
        EACH (roofs, k)
            if (is(at(roofs, k), "levelId", id(at(levels, i))))
                top = at(levels, i);
    if (top && !default_plan_page(layout, top, "Roof Plan", "roof-plan"))
        return false;
    EACH (levels, i) {
        Json *l = at(levels, i);
        EACH (objects, j) {
            Json *o = at(objects, j);
            if (!is(o, "levelId", id(l)))
                continue;
            const char *cat = text(definition(app.lib, o), "category");
            if (_strnicmp(cat, "Electrical", 10) && _strnicmp(cat, "Lighting", 8))
                continue;
            char title[512];
            format_utf8(title, sizeof title, "%.460s Electrical Plan", text(l, "name"));
            if (!default_plan_page(layout, l, title, "electrical-plan"))
                return false;
            break;
        }
    }
    if (!default_3d(layout))
        return false;
    Json *defs = get(app.lib.data, "schedules"), *a = get(layout, "sheets");
    int page = -1;
    EACH (defs, i) {
        const char *key = id(at(defs, i));
        if (SAME(key, "framing") || SAME(key, "wall-schedule") || SAME(key, "room-schedule"))
            continue;
        bool finish0 = SAME(key, "room-finish-schedule");
        if (!finish0) {
            Json *data = schedule_data(p, key, NULL);
            bool empty = !count(data);
            drop(data);
            if (empty)
                continue;
        }
        if (!schedule_on_sheets(layout, page, key, !finish0))
            return false;
        page = count(a) - 1;
        setstr(at(a, page), "name", "Schedules");
    }
    return true;
}
bool default_pages(Json *layout, bool replace) {
    Json *temp = copy(layout);
    if (replace) {
        put(temp, "sheets", node(ARRAY));
        put(temp, "revisions", node(ARRAY));
    }
    bool ok = build_pages(temp);
    if (ok) {
        put(layout, "sheets", copy(get(temp, "sheets")));
        if (replace)
            put(layout, "revisions", node(ARRAY));
        setbool(layout, "_printLayers", true);
    }
    drop(temp);
    return ok;
}
static void print_layers(Json *p) {
    Json *a = ensure(p, "layerSets", ARRAY);
    Json *d = get(find_id(get(app.lib.data, "templates"), "blank"), "plan"), *sets = get(d, "layerSets");
    EACH (sets, i) {
        Json *l = at(sets, i);
        if ((is(l, "id", "floor-plan") || is(l, "id", "foundation-plan") || is(l, "id", "roof-plan")) &&
            !find_id(a, id(l)))
            push(a, copy(l));
    }
    EACH (a, i) {
        Json *l = at(a, i), *over = get(l, "overrides");
        if (over && !get(over, "roof") &&
            (is(l, "id", "electrical-plan") || is(l, "id", "plumbing-plan") || is(l, "id", "hvac-plan"))) {
            setbool(over, "roof", false);
            setbool(over, "roof-trim", false);
        }
    }
}
