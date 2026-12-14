#include "desktop.h"
#include <ctype.h>

#define MAX_LINES 4096
static const char *value(Json *o, const char *key, const char *def) {
    const char *s = text(o, key);
    return *s ? s : def;
}
static double setting(Json *s, const char *key, double initial, double lo, double hi) {
    double d = number(s, key, initial);
    return d >= lo && d <= hi ? d : initial;
}
static bool prefix(const char *s, const char *key) {
    size_t n = strlen(key);
    return n && !_strnicmp(s, key, n) && (!s[n] || strchr("/-_:.", s[n]) || strchr("/-_:.", key[n - 1]));
}
static bool word(const char *s, const char *key) {
    size_t n = strlen(key);
    while (*s) {
        while (*s && !isalnum((unsigned char)*s))
            s++;
        if (!_strnicmp(s, key, n)) {
            const char *end = s + n;
            if (*end == 's')
                end++;
            if (!isalnum((unsigned char)*end))
                return true;
        }
        while (isalnum((unsigned char)*s))
            s++;
    }
    return false;
}
static Json *lookup(Json *list, const char *code, const char *unit, const char *item) {
    Json *best = NULL;
    size_t score = 0;
    EACH (list, i) {
        Json *a = at(list, i);
        const char *k = unit ? text(a, "code") : a->key;
        if (!k || (unit && !is(a, "unit", unit)))
            continue;
        if (!_stricmp(k, code))
            return a;
        size_t rank = 0;
        if (prefix(code, k))
            rank = 100000 + strlen(k);
        else if (unit && score < 100000) {
            Json *words = get(a, "keywords");
            EACH (words, j) {
                const char *kw = str(at(words, j));
                if (!word(code, kw) && !word(item, kw)) {
                    rank = 0;
                    break;
                }
                rank += 1000 + strlen(kw);
            }
        }
        if (rank > score) {
            best = a;
            score = rank;
        }
    }
    return best;
}
Json *quantity(Json *rows, const char *category, const char *code, const char *name, const char *unit,
               double q) {
    if (!(q > 1e-8) || !isfinite(q))
        return NULL;
    Json *r = get(rows, code);
    if (!r) {
        if (count(rows) >= MAX_LINES)
            return NULL;
        r = put(rows, code, node(OBJECT));
        setstr(r, "code", code);
        setstr(r, "category", category);
        setstr(r, "description", name);
        setstr(r, "unit", unit);
    }
    setnum(r, "qty", num(r, "qty") + q);
    return r;
}
void cost_ref(Json *line, Json *o) {
    if (!line || !*id(o) || strlen(id(o)) > 512)
        return;
    Json *refs = ensure(line, "refs", ARRAY);
    if (count(refs) < 256 && !SAME(str(at(refs, count(refs) - 1)), id(o)))
        push(refs, string_value(id(o)));
    if (*text(o, "label") && !*text(line, "label"))
        setstr(line, "label", text(o, "label"));
}
static void rate(Json *r, double amount) {
    if (r)
        setnum(r, "unitCost", amount);
}
static const char *finish_name(Json *p, Json *a, const char *slot, const char *fallback) {
    char key[512];
    snprintf(key, sizeof key, "%s:%s", id(a), slot);
    return value(get(p, "materials"), key, fallback);
}
static double polygon_area(Json *pts) {
    double a = 0;
    EACH (pts, i)
        a += cross(xy(at(pts, i)), xy(at(pts, (i + 1) % count(pts))));
    return fabs(a) * .5;
}
static bool paint_finish(Json *p, const char *mat) {
    Json *def = material_def(app.lib, p, mat);
    return prefix(mat, "paint") || prefix(text(def, "basedOn"), "paint") ||
           prefix(text(def, "category"), "Paint") ||
           (def && !*text(def, "texture") && !strncmp(mat, "custom:", 7));
}
static bool includes_item(Json *scope, Json *o);
typedef struct {
    Json *parts, *level;
    int room, used;
    bool limited;
} CostDetails;
static void record_part(CostDetails *d, Json *p, const char *code, Json *tag, Json *item, double qty,
                        double area, const char *label) {
    if (!d || !d->parts || !(qty > 1e-8))
        return;
    if (!label)
        label = d->room >= 0 ? room_name(app.lib, p, tag) : "Exterior";
    Json *list = ensure(d->parts, code, ARRAY), *part = NULL;
    EACH (list, k) {
        Json *test = at(list, k);
        if (is(test, "levelId", id(d->level)) && num(test, "index") == d->room && is(test, "label", label)) {
            part = test;
            break;
        }
    }
    if (!part) {
        if (d->used >= MAX_LINES) {
            d->limited = true;
            return;
        }
        part = push(list, node(OBJECT));
        setstr(part, "levelId", id(d->level));
        setstr(part, "floor", text(d->level, "name"));
        setnum(part, "index", d->room);
        setstr(part, "label", label);
        if (*id(tag))
            setstr(part, "roomId", id(tag));
        d->used++;
    }
    setnum(part, "qty", num(part, "qty") + qty);
    if (area > 0)
        setnum(part, "area", num(part, "area") + area);
    cost_ref(part, item);
    if (!prefix(code, "object/"))
        cost_ref(part, tag);
}
static void object_parts(CostDetails *d, Json *p, Json *scope, const Faces *faces) {
    if (!d)
        return;
    Json *objects = get(p, "objects");
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!is(o, "levelId", id(d->level)) || !*text(o, "catalogId"))
            continue;
        Json *item = definition(app.lib, o);
        if (cabinet_type(o) || get(item, "plant") || get(item, "fx") || get(item, "mep") ||
            get(item, "electrical") || structure_kind(o) || prefix(text(item, "category"), "Shapes"))
            continue;
        int index = room_at(faces, xy(o));
        Json *tag = index >= 0 ? faces->room[index].tag : NULL;
        if (scope && !includes_item(scope, is(scope, "kind", "room") ? tag : o))
            continue;
        d->room = index;
        char code[256];
        snprintf(code, sizeof code, "object/%s", text(o, "catalogId"));
        const char *label = value(o, "label", tag ? room_name(app.lib, p, tag) : "");
        record_part(d, p, code, tag, o, 1, 0, label);
    }
}
static void paint_note(Json *p, Json *r, double total) {
    Json *s = get(p, "estimateSettings");
    bool primer = is(r, "code", "primer/interior");
    double coverage = primer ? 300 : setting(s, "paintCoverage", 350, 50, 2000);
    double coats = primer ? 1 : setting(s, "paintCoats", 2, 1, 6);
    setnum(r, "area", total);
    char note[160];
    if (units(p) == MM)
        snprintf(note, sizeof note, "%.2f m2 at %.1f m2/L, %g coat%s", total * .09290304,
                 coverage * .09290304 / 3.785411784, coats, coats > 1 ? "s" : "");
    else
        snprintf(note, sizeof note, "%.2f sq ft at %g sq ft/gal, %g coat%s", total, coverage, coats,
                 coats > 1 ? "s" : "");
    setstr(r, "notes", note);
}
static void paint_line(CostDetails *d, Json *p, Json *rows, Json *wall, Json *tag, const char *mat,
                       const char *where, double area) {
    if (area <= 0 || !paint_finish(p, mat))
        return;
    Json *s = get(p, "estimateSettings");
    bool exterior = SAME(where, "exterior"), ceiling = SAME(where, "ceiling");
    bool prime = !exterior && option(s, "primer", true);
    for (int pass = 0; pass <= (int)prime; pass++) {
        char code[384], desc[512];
        double coverage = pass ? 300 : setting(s, "paintCoverage", 350, 50, 2000);
        double coats = pass ? 1 : setting(s, "paintCoats", 2, 1, 6);
        if (pass) {
            strcpy(code, "primer/interior");
            strcpy(desc, "Drywall primer (PVA)");
        } else {
            snprintf(code, sizeof code, "paint/%s/%s", where, mat);
            snprintf(desc, sizeof desc, "%s - %s", value(material_def(app.lib, p, mat), "name", mat),
                     ceiling    ? "ceilings"
                     : exterior ? "exterior walls"
                                : "interior walls");
        }
        Json *r =
            quantity(rows, exterior ? "Siding" : "Interior Trim", code, desc, "gal", area * coats / coverage);
        if (!r)
            continue;
        cost_ref(r, wall);
        cost_ref(r, tag);
        setstr(r, "subcategory", "Paint");
        paint_note(p, r, num(r, "area") + area);
        record_part(d, p, code, exterior ? NULL : tag, wall, area * coats / coverage, area, NULL);
    }
}
static void room_lines(CostDetails *d, Json *p, Json *rows, Room room, RoomMeasure measured,
                       bool construction) {
    Json *tag = room.tag, *s = get(p, "estimateSettings");
    const char *kind = room_kind(app.lib, p, tag);
    if (SAME(kind, "exterior") || (flag(tag, "foundationAuto") && is(tag, "name", "Garage Slab")))
        return;
    double sf = measured.floor / 144;
    char code[256];
    const char *mat = finish_name(p, tag, "floor", value(get(tag, "typeApplied"), "floor", "floor-oak"));
    const char *exclude[] = {"concrete", "asphalt", "gravel", "mulch",     "dirt", "sand",
                             "ground",   "water",   "pavers", "flagstone", "block"};
    bool floor = !SAME(kind, "open-below");
    for (int i = 0; i < COUNT(exclude); i++)
        if (prefix(mat, exclude[i]))
            floor = false;
    if (floor && !construction) {
        snprintf(code, sizeof code, "flooring/%s", mat);
        Json *r = quantity(rows, "Flooring", code, value(material_def(app.lib, p, mat), "name", mat), "sf", sf);
        cost_ref(r, tag);
        if (r)
            record_part(d, p, code, tag, NULL, sf, 0, NULL);
        if (r)
            setnum(r, "waste", setting(s, "flooringWaste", 10, 0, 100));
    }
    if (SAME(kind, "attic") || measured.ceiling <= 0)
        return;
    sf = measured.ceiling / 144;
    const char *type = value(get(tag, "ceiling"), "type", "flat");
    double price = SAME(type, "flat") ? 1.9 : SAME(type, "coffered") ? 3.1 : SAME(type, "tray") ? 2.7 : 2.4;
    snprintf(code, sizeof code, "drywall-ceiling-%s", type);
    char label[192];
    snprintf(label, sizeof label, "Ceiling drywall 1/2 in, %s", type);
    rate(quantity(rows, "Wallboard", code, label, "sf", measured.board / 144), price);
    cost_ref(get(rows, code), tag);
    rate(quantity(rows, "Interior Trim", "crown-tray", "Crown molding, tray ceilings", "lf",
                  measured.crown / 12),
         4.5);
    rate(quantity(rows, "Interior Trim", "coffer-beam", "Coffer box beams", "lf", measured.beams / 12), 28);
    if (construction)
        return;
    mat = finish_name(p, tag, "ceiling", "paint-ceiling");
    if (paint_finish(p, mat)) {
        paint_line(d, p, rows, NULL, tag, mat, "ceiling", sf);
    } else {
        snprintf(code, sizeof code, "ceiling-finish/%s", mat);
        cost_ref(quantity(rows, "Wallboard", code, value(material_def(app.lib, p, mat), "name", mat), "sf", sf),
                 tag);
        record_part(d, p, code, tag, NULL, sf, 0, NULL);
    }
}

static void rail_cost(Json *rows, RailList *list, bool level) {
    int posts = 0, pickets = 0;
    double hand = 0;
    for (int j = 0; j < list->n; j++) {
        RailRun r = list->runs[j];
        double run0 = dist(r.a, r.b);
        if (level) {
            static const char *const names[] = {"balusters", "open", "middle", "solid", "glass", "cable"};
            static const double costs[] = {55, 30, 36, 40, 180, 95};
            int k = 0;
            for (int i = 0; i < COUNT(names); i++)
                if (SAME(names[i], r.style))
                    k = i;
            char code[64], label[80];
            snprintf(code, sizeof code, "railing-%s", names[k]);
            snprintf(label, sizeof label, "Railing, %s", names[k]);
            rate(quantity(rows, "Interior Trim", code, label, "lf", run0 / 12), costs[k]);
            continue;
        }
        posts += r.start + r.end + r.posts;
        pickets += r.pickets;
        hand += hypot(run0, r.zb - r.za) / 12;
    }
    rate(quantity(rows, "Interior Trim", "stair-newel", "Newel post", "ea", posts), 135);
    rate(quantity(rows, "Interior Trim", "stair-baluster", "Baluster", "ea", pickets), 9);
    rate(quantity(rows, "Interior Trim", "stair-handrail", "Handrail", "lf", hand), 14);
    free(list->runs);
}
typedef struct {
    int runs;
    double length;
} StringerCost;
static void count_stringers(void *ctx, const Tread *t) {
    if (!t->flight)
        return;
    StringerCost *cost = ctx;
    if (t->first_step) {
        cost->runs++;
        cost->length += 12;
    }
    cost->length += hypot(dist(t->front[0], t->back[0]), t->step);
}
typedef struct {
    Json *p, *rows, *wall;
} WallTakeoff;
static void add_wall_quantity(WallTakeoff *cost, const char *category, const char *code,
                              const char *description, double area, double amount, bool sheets) {
    Json *r = quantity(cost->rows, category, code, description, sheets ? "ea" : "sf", area);
    if (!r)
        return;
    rate(r, amount);
    cost_ref(r, cost->wall);
    setbool(r, "wallArea", true);
}
static const char *batt_value(const char *stud) {
    if (SAME(stud, "2x3"))
        return "R-11";
    if (SAME(stud, "2x4"))
        return "R-15";
    if (SAME(stud, "2x6"))
        return "R-21";
    if (SAME(stud, "2x8"))
        return "R-30";
    if (SAME(stud, "2x10") || SAME(stud, "2x12"))
        return "R-38";
    return "";
}
static void measure_layer(void *context, Json *type, int i, double area) {
    WallTakeoff *cost = context;
    Json *layers = get(type, "layers"), *l = at(layers, i);
    if (is(l, "role", "air") || area <= 0)
        return;
    const char *mat = text(l, "material"), *name = text(l, "name"), *stud = text(l, "stud");
    char code[512], desc[800], thick[64], size[64];
    format_length(thick, num(l, "thickness"), INCHES, 16);
    snprintf(size, sizeof size, "%.10g", num(l, "thickness"));
    if (is(l, "role", "framing")) {
        if (!flag(l, "insulation"))
            return;
        const char *r = batt_value(stud);
        if (*r)
            snprintf(desc, sizeof desc, "%s batt insulation, %s walls", r, stud);
        else
            snprintf(desc, sizeof desc, "Batt insulation, %s walls", thick);
        snprintf(code, sizeof code, "wall-insulation-%s", *stud ? stud : size);
        add_wall_quantity(cost, "Insulation", code, desc, area, 1.1, false);
    } else if (flag(l, "insulation") || SAME(mat, "insulation")) {
        snprintf(code, sizeof code, "wall-insulation-rigid-%s", size);
        snprintf(desc, sizeof desc, "%s rigid insulation (%s)", thick, name);
        add_wall_quantity(cost, "Insulation", code, desc, area, 1.6, false);
    } else if (SAME(mat, "drywall")) {
        snprintf(code, sizeof code, "drywall-%s", size);
        snprintf(desc, sizeof desc, "%s drywall, 4' x 8' sheets", thick);
        add_wall_quantity(cost, "Wallboard", code, desc, area, 16, true);
    } else if (SAME(mat, "osb") || SAME(mat, "plywood")) {
        bool osb = SAME(mat, "osb");
        snprintf(code, sizeof code, "wall-sheathing-%s-%s", mat, size);
        snprintf(desc, sizeof desc, "%s %s wall sheathing, 4' x 8' sheets", thick, osb ? "OSB" : "plywood");
        add_wall_quantity(cost, "Siding", code, desc, area, osb ? 22 : 38, true);
        bool wrap = false, veneer = false;
        EACH (layers, j) {
            Json *other = at(layers, j);
            const char *m = text(other, "material");
            wrap |= SAME(m, "house-wrap");
            if (j < i)
                veneer |= is(other, "role", "cladding") || prefix(m, "brick") || prefix(m, "stone") ||
                          SAME(m, "flagstone") || prefix(m, "stucco") || prefix(m, "siding") ||
                          prefix(m, "log");
        }
        if (i < num(type, "main") && veneer && !wrap)
            add_wall_quantity(cost, "Siding", "house-wrap", "House wrap", area, .25, false);
    } else if (SAME(mat, "house-wrap"))
        add_wall_quantity(cost, "Siding", "house-wrap", "House wrap", area, .25, false);
    else if (prefix(mat, "concrete")) {
        snprintf(code, sizeof code, "masonry-concrete-%s", size);
        snprintf(desc, sizeof desc, "%s concrete wall", thick);
        add_wall_quantity(cost, "Masonry", code, desc, area, 18, false);
    } else {
        const char *label = value(material_def(app.lib, cost->p, mat), "name", mat);
        bool brick = prefix(mat, "brick"), stone = prefix(mat, "stone") || SAME(mat, "flagstone");
        if (brick || stone || prefix(mat, "block")) {
            snprintf(code, sizeof code, "masonry-%s", mat);
            snprintf(desc, sizeof desc, "%s (%s), %s", name, label, thick);
            add_wall_quantity(cost, "Masonry", code, desc, area, brick ? 14 : stone ? 22 : 12, false);
        } else if (prefix(mat, "siding") || prefix(mat, "log") || prefix(mat, "stucco") ||
                   is(l, "role", "cladding")) {
            snprintf(code, sizeof code, "siding-%s", mat);
            snprintf(desc, sizeof desc, "%s (%s)", name, label);
            add_wall_quantity(cost, "Siding", code, desc, area,
                              prefix(mat, "stucco")                         ? 9
                              : strstr(mat, "shake")                        ? 7
                              : prefix(mat, "siding") || prefix(mat, "log") ? 4.5
                                                                            : 5,
                              false);
        }
    }
}
static void finish_wall_counts(Json *rows) {
    for (int i = count(rows) - 1; i >= 0; i--) {
        Json *r = at(rows, i);
        if (!flag(r, "wallArea"))
            continue;
        unset(r, "wallArea");
        double area = num(r, "qty");
        double net = round(round(area * 10) / 10);
        if (is(r, "unit", "ea")) {
            char note[150];
            snprintf(note, sizeof note, "%.0f sq ft net of openings, +10%% waste", net);
            setstr(r, "notes", note);
            setnum(r, "qty", ceil(area * 1.10 / 32 - 1e-8));
        } else if (net > 0) {
            setnum(r, "qty", net);
            setstr(r, "notes", "Net of openings");
        } else
            remove_at(rows, i);
    }
}
static double paint_area(Json *w, Json *ops, double x, double y) {
    return wall_net_area(w, ops, x, y, 0, INFINITY);
}
static Json *base_cost(Json *rows, Json *item, const char *code, const char *description, const char *unit,
                       double qty, double price) {
    Json *r = quantity(rows, "Foundation", code, description, unit, qty);
    rate(r, price);
    if (item)
        cost_ref(r, item);
    return r;
}
static void concrete_run(Json *rows, Json *item, const char *code, const char *description, double length0,
                         double volume, double price) {
    Json *r = base_cost(rows, item, code, description, "cy", volume / 46656, price);
    if (r)
        setnum(r, "span", num(r, "span") + length0);
}
static void reinforcement(Json *rows, Json *item, double inches) {
    base_cost(rows, item, "rebar-4", "Rebar #4 (1/2\")", "lf", inches * 1.1 / 12, .85);
}
static void stem_cost(Json *p, Json *rows, Json *w, const Faces *faces) {
    Json *f = get(p, "foundation");
    double len = length(vec(w)), sill = sill_depth(p, w), h = fmax(0, num(w, "height") - sill);
    int spans = 0;
    double bolts = 0;
    for (int i = 0; i < faces->edges; i++) {
        Stretch e = faces->edge[i];
        if (e.wall != w)
            continue;
        spans++;
        bolts += ceil((dist(e.a, e.b) - 24) / 72 - 1e-8) + 1;
    }
    if (!spans) {
        spans = 1;
        bolts = ceil((len - 24) / 72 - 1e-8) + 1;
    }
    double bar = fmax(1, ceil(h / 24)) * len + (len / 48 + spans) * h;
    concrete_run(rows, w, "concrete-wall", "Concrete, foundation walls", len, len * num(w, "thickness") * h,
                 175);
    if (has_footing(p, w)) {
        double width = number(w, "footingWidth", number(f, "footingWidth", 16));
        double depth = number(w, "footingDepth", number(f, "footingDepth", 8));
        concrete_run(rows, w, "concrete-footing", "Concrete, wall footings", len, len * width * depth, 165);
        bar += 2 * len;
    }
    reinforcement(rows, w, bar);
    if (sill > 0) {
        double width = number(w, "sillWidth", 5.5), qty = clamp(round(number(w, "sillCount", 1)), 1, 4);
        static const double sizes[] = {3.5, 5.5, 7.25, 9.25, 11.25}, prices[] = {1.35, 1.85, 2.6, 3.4, 4.3};
        int size = 0;
        while (size < COUNT(sizes) - 1 && width > sizes[size] + .01)
            size++;
        char name[64], code[40];
        snprintf(name, sizeof name, "Sill plate, treated 2x%d", 4 + 2 * size);
        snprintf(code, sizeof code, "sill-pt-2x%d", 4 + 2 * size);
        base_cost(rows, w, code, name, "lf", len * qty * 1.05 / 12, prices[size]);
        base_cost(rows, w, "sill-gasket", "Sill seal gasket", "lf", len / 12, .30);
        base_cost(rows, w, "anchor-bolt", "Anchor bolt 1/2\" x 10\" with nut and washer", "ea", bolts, 2.75);
    }
    base_cost(rows, w, "foundation-vent", "Foundation vent, 8\" x 16\"", "ea",
              foundation_vents(p, w, faces, NULL, NULL), 18);
}
static void foundation_cost(Json *p, Json *rows, const char *level, double slab_area, double crawl_area) {
    Json *f = get(p, "foundation");
    bool slab = is(f, "type", "slab"), piers = is(f, "type", "piers");
    if (!flag(f, "built"))
        return;
    double t = number(f, "slabThickness", 4);
    if ((slab || piers) && (!level || SAME(level, slab ? id(site_floor(p)) : text(f, "levelId")))) {
        Json *layout = foundation_layout(p), *loops = get(layout, "loops");
        if (slab) {
            double run = 0, volume = 0;
            EACH (loops, i) {
                Json *loop = at(loops, i), *piece = monolithic_slab(p, loop);
                Json *holes = slab_cuts(p, piece);
                double area = sheet_area(loop, holes);
                drop(holes);
                slab_area += area;
                volume += fmax(0, slab_volume(p, piece) - t * area);
                EACH (loop, j)
                    run += dist(xy(at(loop, j)), xy(at(loop, (j + 1) % count(loop))));
                drop(piece);
            }
            Json *bearing = get(layout, "bearing");
            double width = number(f, "footingWidth", 16), depth = fmax(0, number(f, "slabEdgeDepth", 20) - t);
            EACH (bearing, i) {
                double span = length(vec(at(bearing, i)));
                run += span;
                volume += span * width * depth;
            }
            concrete_run(rows, f, "concrete-slab-edge", "Concrete, thickened slab edge", run, volume, 165);
            reinforcement(rows, f, 2 * run);
        } else {
            Json *beams = get(layout, "beams");
            int n = count(get(layout, "piers"));
            double pad = pier_pad(f), d = number(f, "pierDiameter", 12), run = 0;
            double volume = n * (pad * pad * number(f, "footingDepth", 8) + PI * d * d * .25 * 20);
            Json *concrete =
                base_cost(rows, f, "concrete-pier", "Concrete, piers and pads", "cy", volume / 46656, 175);
            char note[96], tube[96];
            snprintf(note, sizeof note, "%d piers on %.0f\" x %.0f\" pads", n, pad, pad);
            if (concrete)
                setstr(concrete, "notes", note);
            snprintf(tube, sizeof tube, "Pier form tube, %g\"", d);
            base_cost(rows, f, "pier-form", tube, "ea", n, 22);
            base_cost(rows, f, "post-pt-6x6", "Post, 6x6 treated", "ea", n, 38);
            EACH (beams, i)
                run += length(vec(at(beams, i)));
            base_cost(rows, f, "beam-pt-3-2x10", "Beam, 3-ply 2x10 treated", "lf", ceil(run / 12 - 1e-8), 9.5);
            reinforcement(rows, f, n * 4 * pad);
        }
        drop(layout);
    }
    char label[96], note[96];
    snprintf(label, sizeof label, "Concrete, slab (%g\")", t);
    Json *line = base_cost(rows, f, "concrete-slab", label, "cy", slab_area * t / 46656, 150);
    snprintf(note, sizeof note, "%.0f sf", ceil(slab_area / 144));
    if (line)
        setstr(line, "notes", note);
    base_cost(rows, f, "gravel-base", "Gravel base under slab (4\")", "cy", slab_area * 4 / 46656, 48);
    base_cost(rows, f, "wire-mesh", "Welded wire mesh, 6x6 W1.4", "sf", ceil(slab_area * 1.1 / 144 - 1e-8),
              .32);
    line = base_cost(rows, f, "vapor-barrier-6mil", "Vapor barrier, 6 mil poly", "sf",
                     ceil((slab_area + crawl_area) * 1.1 / 144 - 1e-8), .18);
    if (line && crawl_area > 0) {
        snprintf(note, sizeof note, "%.0f sf of crawlspace floor", ceil(crawl_area / 144));
        setstr(line, "notes", note);
    }
}
static void finish_foundation_counts(Json *rows) {
    EACH (rows, i) {
        Json *r = at(rows, i);
        if (!is(r, "category", "Foundation"))
            continue;
        if (get(r, "span")) {
            char note[100];
            snprintf(note, sizeof note, "%.0f lf of %s", ceil(num(r, "span") / 12),
                     is(r, "code", "concrete-wall") ? "wall" : "footing");
            unset(r, "span");
            setstr(r, "notes", note);
        }
        if (is(r, "code", "rebar-4"))
            setstr(r, "notes", "Includes 10% for laps");
        if (is(r, "unit", "cy") &&
            (strncmp(text(r, "code"), "concrete-", 9) == 0 || is(r, "code", "gravel-base")))
            setnum(r, "qty", ceil(num(r, "qty") * 10 - 1e-8) / 10);
        if (is(r, "unit", "lf") && (is(r, "code", "rebar-4") || strncmp(text(r, "code"), "sill-", 5) == 0))
            setnum(r, "qty", ceil(num(r, "qty") - 1e-8));
    }
}
static void wall_lines(Json *p, Json *rows, Json *neighbors, Json *w, const Faces *faces) {
    if (is(w, "kind", "railing")) {
        RailList list = {0};
        railing_runs(p, w, &list);
        rail_cost(rows, &list, true);
        return;
    }
    if (is(w, "kind", "divider") || is(w, "kind", "deck-railing"))
        return;
    Json *ops = get(p, "openings");
    double len = length(vec(w));
    if (is(w, "kind", "slab-footing")) {
        concrete_run(rows, w, "concrete-slab-footing", "Concrete, slab footings", len,
                     len * num(w, "thickness") * fmax(0, num(w, "height")), 165);
        reinforcement(rows, w, 2 * len);
        return;
    }
    if (is(w, "kind", "foundation")) {
        stem_cost(p, rows, w, faces);
        return;
    }
    bool exterior = *text(w, "extSide") || num(w, "thickness") > 5;
    double sf = paint_area(w, ops, 0, len);
    Json *layers = get(find_id(get(p, "wallTypes"), text(w, "typeId")), "layers");
    if (count(layers)) {
        WallTakeoff context = {p, rows, w};
        measure_wall_layers(p, neighbors, w, measure_layer, &context);
    } else {
        if (exterior)
            quantity(rows, "Insulation", "insulation", "Wall insulation", "sf", sf);
        cost_ref(quantity(rows, "Wallboard", "drywall", "Wall drywall", "sf", sf * (exterior ? 1 : 2)), w);
    }
}

static void roof_supplies(Json *p, Json *rows, const char *level) {
    Json *s = settings(p), *sup = get(s, "roofSupply"), *levels = get(p, "levels"),
         *planes = get(p, "roofPlanes");
    double len[EDGE_KINDS] = {0}, shadow = 0, frieze = 0, gutter = 0, cap = 0, soffit = 0;
    int spouts = 0;
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (level && !SAME(level, id(l)))
            continue;
        RoofLine *lines;
        int n = roof_lines(p, l, &lines);
        for (int j = 0; j < n; j++) {
            RoofLine e = lines[j];
            Json *o = e.plane;
            double feet = e.span / 12;
            len[e.kind] += feet;
            if (e.gutter) {
                gutter += feet;
                spouts += e.down_a + e.down_b;
            }
            if ((e.kind == EDGE_HIP || e.kind == EDGE_RIDGE) && roof_option(s, o, "ridgeCaps"))
                cap += feet;
            if ((e.kind == EDGE_EAVE || e.kind == EDGE_RAKE) && roof_option(s, o, "shadowBoards"))
                shadow += feet;
            if (e.kind == EDGE_EAVE && roof_option(s, o, "frieze") && !get(o, "dormerId") &&
                !flag(get(e.wall, "roof"), "noFrieze"))
                frieze += feet;
        }
        free(lines);
        double area = 0;
        EACH (planes, j) {
            Json *o = at(planes, j);
            if (is(o, "levelId", id(l)) && !get(o, "dormerId"))
                area += polygon_area(get(o, "outline"));
        }
        if (area > 0)
            soffit += fmax(0, area - roof_covered(p, i)) / 144;
    }
    double drip = (option(sup, "dripEdgeEave", true) ? len[EDGE_EAVE] : 0) +
                  (option(sup, "dripEdgeGable", true) ? len[EDGE_RAKE] : 0);
    const char *roof = "Roofing", *trim = "Exterior Trim";
    rate(quantity(rows, roof, "roof-drip-edge-lf", "Metal drip edge", "lf", ceil(drip * 1.05 - 1e-9)), 1.35);
    rate(quantity(rows, roof, "roof-ridge-cap-lf", "Ridge and hip cap", "lf", ceil(cap - 1e-9)), 3.25);
    if (flag(sup, "ridgeVent"))
        rate(quantity(rows, roof, "roof-ridge-vent-lf", "Ridge vent", "lf", ceil(len[EDGE_RIDGE] - 1e-9)),
             4.75);
    if (option(sup, "valleyFlashing", true))
        rate(quantity(rows, roof, "roof-valley-lf", "Valley flashing", "lf", ceil(len[EDGE_VALLEY] - 1e-9)),
             4.5);
    if (option(sup, "edgeFlashing", true))
        rate(quantity(rows, roof, "roof-wall-flashing-lf", "Step and wall flashing", "lf",
                      ceil(len[EDGE_WALL] - 1e-9)),
             3);
    bool half = is(s, "roofGutterStyle", "half-round");
    rate(quantity(rows, trim, half ? "gutter-hr6-lf" : "gutter-k5-lf",
                  half ? "Half-round gutter, 6 in" : "K-style gutter, 5 in", "lf", ceil(gutter - 1e-9)),
         half ? 11 : 7.5);
    rate(quantity(rows, trim, "downspout-ea", "Downspout with elbows", "ea", spouts), 55);
    rate(quantity(rows, trim, "fascia-lf", "Fascia board", "lf",
                  ceil((len[EDGE_EAVE] + len[EDGE_RAKE] + len[EDGE_TOP]) * 1.05 - 1e-9)),
         4.25);
    rate(quantity(rows, trim, "shadow-board-lf", "Shadow board", "lf", ceil(shadow * 1.05 - 1e-9)), 3.1);
    rate(quantity(rows, trim, "frieze-lf", "Frieze board", "lf", ceil(frieze - 1e-9)), 3.6);
    rate(quantity(rows, trim, "soffit-sf",
                  is(s, "soffit", "sloped") ? "Sloped soffit, vented" : "Boxed soffit, vented", "sf",
                  ceil(soffit - 1e-9)),
         5.5);
    Json *sky = get(p, "skylights"), *dm = get(p, "dormers");
    EACH (sky, i) {
        Json *o = at(sky, i);
        if (flag(o, "hole") || (level && !is(o, "levelId", level)))
            continue;
        rate(quantity(rows, roof, "skylight-ea", "Skylight with flashing kit", "ea", 1), 680);
        if (flag(o, "shaft"))
            rate(quantity(rows, roof, "skylight-shaft-ea", "Light shaft framing and drywall", "ea", 1), 450);
    }
    EACH (dm, i)
        if (!level || is(at(dm, i), "levelId", level))
            rate(quantity(rows, roof, "dormer-ea", "Dormer framing, sheathing and flashing", "ea", 1), 2400);
}

static double stock_feet(double inches) {
    return clamp(ceil(inches / 24) * 2, 8, 20);
}
static void deck_cost(Json *p, Json *rows, Deck d) {
    char code[256], label[512];
    const char *mat = d.material ? d.material : "";
    const char *name = value(material_def(app.lib, p, mat), "name", mat);
    if (d.slab) {
        double area = fabs(ring_area(d.outline, d.n));
        if (d.patio) {
            if (!strncmp(mat, "concrete", 8))
                rate(quantity(rows, "Foundation", "concrete-patio", "Concrete, patio slab", "cy",
                              ceil(area * d.thickness * 10 / 46656) / 10),
                     150);
            else {
                snprintf(code, sizeof code, "paving-%s", mat);
                snprintf(label, sizeof label, "%s paving", name);
                rate(quantity(rows, "Foundation", code, label, "sf", ceil(area / 144 * 1.05)),
                     strstr(mat, "flagstone") ? 9.5 : 5.5);
            }
            rate(quantity(rows, "Foundation", "gravel-base", "Gravel base under patio (4 in)", "cy",
                          ceil(area * 40 / 46656) / 10),
                 48);
        } else {
            rate(quantity(rows, "Foundation", "concrete-porch", "Concrete, porch slab and fill", "cy",
                          ceil(area * d.thickness * 10 / 46656) / 10),
                 150);
            rate(
                quantity(rows, "Foundation", "concrete-steps", "Concrete steps", "ea", d.counts[DK_STEP_BLOCK]),
                95);
        }
    } else if (d.n >= 3) {
        snprintf(code, sizeof code, "decking-%s", mat);
        snprintf(label, sizeof label, "Decking, %s 5/4 x %.0f", name,
                 floor(number(d.cfg, "boardWidth", 5.5) + 1));
        Json *boards = quantity(rows, "Framing", code, label, "lf",
                                ceil((d.plank_length * 1.1 + d.lengths[DK_STEP]) / 12));
        if (boards)
            setstr(boards, "notes", "Includes 10% waste");
        rate(boards, 3.6);
        const char *stock = d.post_width < 4 ? "4x4" : "6x6";
        for (int i = 0; i < d.used; i++) {
            DeckPart t = d.parts[i];
            if (t.type == DK_JOIST) {
                double ft = stock_feet(t.length);
                snprintf(code, sizeof code, "joist-pt-%s-%.0f", d.joist_size, ft);
                snprintf(label, sizeof label, "Joist, %s treated, %.0f ft", d.joist_size, ft);
                rate(quantity(rows, "Framing", code, label, "ea", 1), ft * d.joist_depth / 7.25 * 1.9);
            } else if (t.type == DK_POST) {
                double ft = stock_feet(t.depth + 12);
                snprintf(code, sizeof code, "post-pt-%s-%.0f", stock, ft);
                snprintf(label, sizeof label, "Post, %s treated, %.0f ft", stock, ft);
                rate(quantity(rows, "Framing", code, label, "ea", 1), ft * (d.post_width < 4 ? 2.2 : 4.5));
            }
        }
        snprintf(code, sizeof code, "post-base-%s", stock);
        snprintf(label, sizeof label, "Post base, %s", stock);
        rate(quantity(rows, "Hardware", code, label, "ea", d.counts[DK_POST]), d.post_width < 4 ? 14 : 22);
        snprintf(code, sizeof code, "joist-hanger-%s", d.joist_size);
        snprintf(label, sizeof label, "Joist hanger, %s", d.joist_size);
        rate(quantity(rows, "Hardware", code, label, "ea", 2 * d.counts[DK_JOIST]), 1.6);
        for (int i = 0; i < 2; i++) {
            snprintf(code, sizeof code, "%s-pt-%s", i ? "ledger" : "rim", d.joist_size);
            snprintf(label, sizeof label, "%s, %s treated", i ? "Ledger" : "Rim joist", d.joist_size);
            rate(quantity(rows, "Framing", code, label, "lf", ceil(d.lengths[i ? DK_LEDGER : DK_RIM] / 12)),
                 2.1);
        }
        rate(quantity(rows, "Hardware", "ledger-lag", "Ledger lag screws 1/2 x 4 in", "ea",
                      2 * ceil(d.lengths[DK_LEDGER] / 16)),
             1.2);
        snprintf(code, sizeof code, "beam-pt-%d-%s", d.plies, d.beam_size);
        snprintf(label, sizeof label, "Beam, %d-ply %s treated", d.plies, d.beam_size);
        rate(quantity(rows, "Framing", code, label, "lf", ceil(d.lengths[DK_BEAM] / 12)),
             3.25 * d.plies * d.beam_depth / 9.25);
        Json *pads = quantity(rows, "Foundation", "footing-deck", "Deck footing, 16 in diameter x 42 in", "ea",
                              d.counts[DK_FOOT]);
        if (pads) {
            snprintf(label, sizeof label, "%.1f cy of concrete",
                     ceil(PI * 64 * 42 * num(pads, "qty") / 46656 * 10) / 10);
            setstr(pads, "notes", label);
        }
        rate(pads, 12);
        rate(quantity(rows, "Framing", "stringer-pt-2x12", "Stair stringer, 2x12 treated", "ea",
                      d.counts[DK_STRINGER]),
             28);
        rate(quantity(rows, "Foundation", "landing-pad", "Concrete landing pad", "ea", d.counts[DK_PAD]), 140);
        rate(quantity(rows, "Framing", "deck-skirt", "Skirt boards", "lf", ceil(d.lengths[DK_SKIRT] / 12)), 6);
    }
    rate(quantity(rows, "Framing", "deck-gate", "Deck gate with hardware", "ea", d.counts[DK_GATE]), 180);
    rate(quantity(rows, "Framing", "porch-beam", "Porch beam, 3-ply 2x10 wrapped", "lf",
                  ceil(d.lengths[DK_LINTEL] / 12)),
         14);
    if (d.counts[DK_LINTEL])
        rate(quantity(rows, "Framing", "porch-post", "Porch post, 6x6 wrapped", "ea", d.counts[DK_COLUMN]), 85);
    if (d.rails.n && !d.counts[DK_GATE]) {
        double len = 0;
        for (int i = 0; i < d.rails.n; i++)
            if (d.rails.runs[i].step <= .001)
                len += dist(d.rails.runs[i].a, d.rails.runs[i].b);
        const char *style = d.rails.runs[0].style;
        snprintf(code, sizeof code, "railing-%s", style);
        snprintf(label, sizeof label, "Deck railing, %s", style);
        rate(quantity(rows, "Framing", code, label, "lf", ceil(len / 12)), SAME(style, "glass")   ? 120
                                                                           : SAME(style, "cable") ? 85
                                                                           : SAME(style, "metal") ? 60
                                                                                                  : 42);
    }
    free_deck(&d);
}

static void cost_code(char *out, size_t cap, const char *key) {
    size_t n = 0;
    for (const unsigned char *p = (const unsigned char *)key; *p && n + 1 < cap; p++) {
        if (isalnum(*p))
            out[n++] = (char)tolower(*p);
        else if (!n || out[n - 1] != '-')
            out[n++] = '-';
    }
    out[n] = 0;
}
static void cost_alias(Json *line, const char *key) {
    if (line && !is(line, "code", key))
        setstr(line, "legacyCode", key);
}
static void equipment_cost(Json *rows, Json *o, Json *item) {
    Json *def = get(item, "mep");
    if (num(def, "cost") <= 0)
        return;
    Json *rating = node(OBJECT);
    mep_capacity(rating, o, item);
    const char *cap = is(rating, "rating", "-") ? "" : text(rating, "rating");
    char code[512], name[640], key[640], extra[384] = "", old[256];
    snprintf(key, sizeof key, "%s|%s", id(item), cap);
    cost_code(code, sizeof code, key);
    const char *title = text(item, "name");
    for (const char *part = cap; *part;) {
        const char *end = strstr(part, ", ");
        size_t len = end ? (size_t)(end - part) : strlen(part);
        bool shown = false;
        for (const char *p = title; *p && !shown; p++)
            shown = !_strnicmp(p, part, len);
        size_t n = strlen(extra);
        if (!shown && n + len + 3 <= sizeof extra)
            format_utf8(extra + n, sizeof extra - n, "%s%.*s", n ? ", " : "", (int)len, part);
        if (!end)
            break;
        part = end + 2;
    }
    snprintf(name, sizeof name, "%s%s%s%s", title, *extra ? " (" : "", extra, *extra ? ")" : "");
    const char *category = prefix(text(item, "category"), "Mechanical/HVAC") ? "HVAC" : "Plumbing";
    Json *line = quantity(rows, category, code, name, "ea", 1);
    rate(line, num(def, "cost"));
    cost_ref(line, o);
    snprintf(old, sizeof old, "equipment-%s", id(item));
    cost_alias(line, old);
    drop(rating);
}
static double cabinet_price(Cabinet c) {
    double w = c.width;
    if (c.filler)
        return round(25 + 4 * w + (SAME(c.family, "tall") ? 30 : 0));
    if (SAME(c.type, "shelf"))
        return round(20 + 1.5 * w);
    if (SAME(c.type, "partition"))
        return round(40 + 2 * c.depth);
    if (SAME(c.type, "corner"))
        return 520;
    if (SAME(c.type, "oven"))
        return 1150;
    if (SAME(c.type, "fridge"))
        return 780;
    if (c.island)
        return round(420 + 16 * w);
    if (SAME(c.type, "sink"))
        return round(140 + 11 * w);
    if (SAME(c.type, "drawer"))
        return round(160 + 15 * w);
    if (c.wall)
        return round(70 + 9 * w + 2.5 * fmax(0, c.height - 30));
    if (SAME(c.family, "tall"))
        return round(260 + 24 * w);
    if (c.vanity)
        return round(160 + 13 * w);
    return round(110 + 12 * w);
}
static double counter_price(const char *mat) {
    const char *codes[] = {"counter-quartz-white",  "counter-quartz-gray", "counter-granite-black",
                           "counter-granite-brown", "counter-marble",      "counter-butcher-block",
                           "counter-laminate",      "counter-concrete",    "counter-soapstone"};
    const double price[] = {75, 75, 62, 58, 95, 48, 28, 85, 90};
    for (int i = 0; i < COUNT(codes); i++)
        if (SAME(mat, codes[i]))
            return price[i];
    return 60;
}
void cabinet_takeoff(Json *p, Json *rows, const char *level) {
    Json *objects = get(p, "objects"), *levels = get(p, "levels");
    char code[512], name[512];
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!cabinet_type(o) || (level && !is(o, "levelId", level)))
            continue;
        Cabinet c = cabinet(p, o);
        char label[128];
        cabinet_label(p, o, label);
        const char *style = str(cabinet_setting(p, o, "doorStyle")), *finish0 = cabinet_material(p, o, "door");
        char legacy[320];
        snprintf(legacy, sizeof legacy, "cabinet-%s-%s", *label ? label : c.type, c.type);
        snprintf(code, sizeof code, "cabinet-%s", label);
        for (char *q = code; *q; q++)
            *q = (char)tolower((unsigned char)*q);
        const char *style_name = SAME(style, "raised")  ? "Raised panel"
                                 : SAME(style, "slab")  ? "Slab"
                                 : SAME(style, "glass") ? "Glass"
                                 : SAME(style, "open")  ? "Open"
                                                        : "Shaker";
        const char *finish_label = value(material_def(app.lib, p, finish0), "name", finish0);
        snprintf(name, sizeof name, "%s%s%s, %s, %s", label, *label ? " - " : "", text(c.kind, "typeLabel"),
                 style_name, finish_label);
        /* Unlabeled partitions and shelves have distinct descriptions and prices. */
        Json *entry = quantity(rows, "Cabinets", *label ? code : legacy, name, "ea", 1);
        if (entry) {
            setstr(entry, "code", code);
            cost_alias(entry, legacy);
            cost_ref(entry, o);
            if (!get(entry, "unitCost"))
                rate(entry, cabinet_price(c));
        }
        const char *hw = str(cabinet_setting(p, o, "hardware"));
        if (!SAME(hw, "none")) {
            int count0, n = 0;
            CabinetFace *faces = all_cabinet_faces(p, c, &count0);
            for (int j = 0; j < count0; j++) {
                CabinetFace f = faces[j];
                if (SAME(f.kind, "door"))
                    n++;
                else if (SAME(f.kind, "drawer"))
                    n += SAME(hw, "knob") && dist(f.a, f.b) > 24 ? 2 : 1;
            }
            free(faces);
            const char *mat = cabinet_material(p, o, "hardware");
            snprintf(code, sizeof code, "cabinet-hw-%s-%s", hw, mat);
            snprintf(name, sizeof name, "Cabinet %s, %s", hw, mat);
            if (n)
                rate(quantity(rows, "Hardware", code, name, "ea", n), SAME(hw, "knob")  ? 6
                                                                      : SAME(hw, "cup") ? 8
                                                                                        : 9);
        }
        Basin bs[2];
        int count0 = cabinet_basins(c, bs);
        if (count0 && bs[0].cooktop)
            rate(quantity(rows, "Appliance", "cooktop-30", "Island cooktop", "ea", 1), 1100);
        else if (count0) {
            const char *type = c.vanity                         ? (bs[0].vessel ? "Vessel"
                                                                   : bs[0].oval ? "Undermount"
                                                                                : "Integrated")
                               : bs[0].apron                    ? "Farmhouse"
                               : count0 == 2                    ? "Double bowl"
                               : is(c.props, "sink", "drop-in") ? "Drop-in"
                                                                : "Undermount";
            const char *kind = c.vanity ? "vanity" : "kitchen";
            const char *variant = c.vanity      ? (bs[0].vessel ? "vessel"
                                                   : bs[0].oval ? "undermount"
                                                                : "integrated")
                                  : bs[0].apron ? "farmhouse"
                                  : count0 == 2 ? "double"
                                  : is(c.props, "sink", "single") || is(c.props, "sink", "drop-in")
                                      ? "single"
                                      : "undermount";
            snprintf(legacy, sizeof legacy, "sink-%s-%s", kind, type);
            snprintf(code, sizeof code, "sink-%s-%s", kind, variant);
            const char *desc = c.vanity                  ? (bs[0].vessel ? "Vessel lavatory sink"
                                                            : bs[0].oval ? "Undermount lavatory sink"
                                                                         : "Integrated vanity top bowl")
                               : bs[0].apron             ? "Farmhouse (apron) sink"
                               : count0 == 2             ? "Double bowl kitchen sink"
                               : SAME(variant, "single") ? "Drop-in kitchen sink"
                                                         : "Undermount kitchen sink";
            Json *bowl = quantity(rows, "Fixtures", code, desc, "ea", c.vanity ? count0 : 1);
            rate(bowl, c.vanity ? 140 : bs[0].apron ? 650 : 320);
            cost_alias(bowl, legacy);
            cost_ref(bowl, o);
            if (bs[0].show_faucet)
                rate(quantity(rows, "Fixtures", c.vanity ? "faucet-vanity" : "faucet-kitchen",
                              c.vanity ? "Lavatory faucet" : "Kitchen faucet", "ea", c.vanity ? count0 : 1),
                     c.vanity ? 160 : 260);
        }
        if (SAME(c.type, "oven"))
            rate(quantity(rows, "Appliance", "wall-oven-double", "Double wall oven", "ea", 1), 2800);
        if (SAME(c.type, "wall-microwave") && option(c.props, "microwave", true))
            rate(quantity(rows, "Appliance", "microwave-otr", "Over-the-range microwave", "ea", 1), 420);
    }
    EACH (levels, j) {
        Json *l = at(levels, j);
        if (level && !SAME(id(l), level))
            continue;
        Kitchen kit = counter_runs(p, l);
        for (int i = 0; i < kit.n; i++) {
            Counter t = kit.tops[i];
            const char *m = t.material;
            double area = t.area;
            int edges = count(t.outline);
            for (int x = 0; t.waterfall && x < edges; x++)
                if (t.waterfall[x])
                    area += dist(xy(at(t.outline, x)), xy(at(t.outline, (x + 1) % edges))) * t.bottom;
            bool custom = !cabinet_type(t.owner);
            snprintf(code, sizeof code, custom ? "countertop-custom-%s" : "countertop-%s", m);
            snprintf(name, sizeof name, "%sountertop, %s", custom ? "Custom c" : "C",
                     value(material_def(app.lib, p, m), "name", m));
            Json *row = quantity(rows, "Countertops", code, name, "sf", area / 144);
            rate(row, custom ? 75 : counter_price(m));
            cost_ref(row, t.owner);
            if (custom) {
                snprintf(code, sizeof code, "countertop-%s", m);
                cost_alias(row, code);
            }
        }
        for (int i = 0; i < kit.ns; i++) {
            Splash sp = kit.splash[i];
            const char *m = sp.material;
            bool custom = !cabinet_type(sp.owner);
            snprintf(code, sizeof code, custom ? "backsplash-custom-%s" : "backsplash-%s", m);
            snprintf(name, sizeof name, "%sacksplash, %s", custom ? "Custom b" : "B",
                     value(material_def(app.lib, p, m), "name", m));
            Json *row =
                quantity(rows, "Countertops", code, name, "sf", (sp.top - sp.bottom) * dist(sp.a, sp.b) / 144);
            rate(row, !custom && !strncmp(m, "counter-", 8) ? counter_price(m) : 22);
            cost_ref(row, sp.owner);
            if (custom) {
                snprintf(code, sizeof code, "backsplash-%s", m);
                cost_alias(row, code);
            }
        }
        for (int i = 0; i < kit.nf; i++) {
            Json *owner = kit.fill[i].owner;
            Cabinet box = cabinet(p, owner);
            const char *family = box.wall ? "wall" : SAME(box.family, "tall") ? "tall" : "base";
            snprintf(code, sizeof code, "cabinet-filler-%s", family);
            snprintf(name, sizeof name, "Cabinet filler (%s, automatic)",
                     SAME(family, "tall") ? "full height" : family);
            Json *row = quantity(rows, "Cabinets", code, name, "ea", 1);
            cost_ref(row, owner);
            rate(row, 45);
        }
        free_kitchen(&kit);
    }
    EACH (rows, k) {
        Json *r = at(rows, k);
        if (is(r, "category", "Countertops") && is(r, "unit", "sf"))
            setnum(r, "qty", round(num(r, "qty") * 10) / 10);
    }
}
static void landscape_description(Json *p, Json *r) {
    char note[640], name[384];
    const char *code = text(r, "code");
    int n = (int)num(r, "areas");
    if (n) {
        char count0[56];
        snprintf(count0, sizeof count0, "%d area%s", n, n == 1 ? "" : "s");
        if (SAME(code, "mulch-beds"))
            snprintf(note, sizeof note, "%s, %.0f sf, includes 10%% settlement", count0,
                     round(num(r, "area") / 144));
        else if (SAME(code, "pond-lined") || SAME(code, "sod-region"))
            snprintf(note, sizeof note, "%s", count0);
        else {
            const char *mat = text(r, "surface");
            char kinds[384] = "", volume[100] = "";
            Json *types = get(r, "kinds"), *defs = property(app.lib.data, "site.paved");
            EACH (types, k) {
                const char *label = value(get(defs, at(types, k)->key), "label", at(types, k)->key);
                size_t used = strlen(kinds);
                snprintf(kinds + used, sizeof kinds - used, "%s%s", used ? ", " : "", label);
            }
            for (char *q = kinds; *q; q++)
                *q = (char)tolower((unsigned char)*q);
            if (prefix(mat, "concrete") || SAME(mat, "gravel") || SAME(mat, "asphalt")) {
                double inches = num(r, "volume") * (SAME(mat, "gravel") ? 1.1 : 1.05);
                bool metric = units(p) >= MM;
                snprintf(volume, sizeof volume, ", about %.2f %s",
                         metric ? inches * pow(.0254, 3) : inches / 46656, metric ? "m³" : "cu yd");
            }
            snprintf(note, sizeof note, "%s, %s%s", count0, kinds, volume);
        }
        setstr(r, "notes", note);
        unset(r, "areas");
        unset(r, "surface");
        unset(r, "kinds");
        unset(r, "area");
        unset(r, "volume");
    } else if (get(r, "posts")) {
        snprintf(note, sizeof note, "%.0f posts included", num(r, "posts"));
        setstr(r, "notes", note);
        snprintf(name, sizeof name, "Fence, %s, %.0f\" high (installed)", text(r, "style"),
                 round(num(r, "height")));
        setstr(r, "description", name);
        unset(r, "style");
        unset(r, "height");
    } else if (get(r, "run")) {
        snprintf(note, sizeof note, "%g lf", round(num(r, "run") * 100 / 12) / 100);
        setstr(r, "notes", note);
        unset(r, "run");
    }
    /* Installed prices already include labor. An explicit project
       override still wins when the price list is applied. */
    if (get(r, "unitCost"))
        setnum(r, "labor", 0);
    setnum(r, "qty", round(num(r, "qty") * 100) / 100);
}
static void selected_landscape(Json *p, Json *rows, Json *scope) {
    Json *paved = get(p, "paved"), *fences = get(p, "fences"), *walls = get(p, "terrainWalls"),
         *t = get(p, "terrain");
    Json *refs = get(scope, "refs");
    bool terrain = !scope;
    EACH (refs, i)
        if (is(at(refs, i), "type", "terrain"))
            terrain = true;
    terrain = terrain && t && t->kind == OBJECT;
    const char *cat = "Landscaping";
    char name[256], code[256];
    double covered = 0;
    int start = count(rows);
    EACH (paved, i) {
        Json *o = at(paved, i), *pts = get(o, "pts");
        bool selected = includes_item(scope, o);
        if (!selected && !terrain)
            continue;
        Json *ring = site_polygon(o);
        double area = polygon_area(ring), sf = area / 144;
        drop(ring);
        if (terrain) {
            bool within = count(get(t, "perimeter")) < 3;
            EACH (pts, j)
                if (in_outline(get(t, "perimeter"), xy(at(pts, j)))) {
                    within = true;
                    break;
                }
            if (within)
                covered += area;
        }
        if (!selected)
            continue;
        double volume = area * number(o, "thickness", 3);
        const char *mat = site_surface(p, o);
        Json *r;
        if (is(o, "kind", "pond") || SAME(mat, "water")) {
            r = quantity(rows, cat, "pond-lined", "Pond, excavated and lined", "sf", sf);
            rate(r, 14);
        } else if (is(o, "kind", "grass") || SAME(mat, "ground-grass"))
            r = quantity(rows, cat, "sod-region", "Sod (grass regions)", "sf", sf);
        else if (SAME(mat, "mulch"))
            r = quantity(rows, cat, "mulch-beds", "Mulch (garden beds and paths)", "cy", volume * 1.1 / 46656);
        else {
            double cost = SAME(mat, "concrete-broom")     ? 8.5
                          : SAME(mat, "concrete-stamped") ? 14
                          : SAME(mat, "asphalt")          ? 5
                          : SAME(mat, "pavers-brick")     ? 20
                          : SAME(mat, "pavers-gray")      ? 17
                          : SAME(mat, "gravel")           ? 2.5
                          : SAME(mat, "flagstone")        ? 24
                          : SAME(mat, "sand")             ? 2
                          : SAME(mat, "dirt")             ? 1.5
                                                          : 8;
            const char *label = value(find_id(property(app.lib.data, "site.materials"), mat), "label", mat);
            snprintf(name, sizeof name, "%s paving (installed)", label);
            snprintf(code, sizeof code, "paving-%s", mat);
            r = quantity(rows, cat, code, name, "sf", sf);
            rate(r, cost);
        }
        if (r) {
            cost_ref(r, o);
            setnum(r, "areas", num(r, "areas") + 1);
            setnum(r, "area", num(r, "area") + area);
            setnum(r, "volume", num(r, "volume") + volume);
            setstr(r, "surface", mat);
            setbool(ensure(r, "kinds", OBJECT), text(o, "kind"), true);
        }
        if (is(o, "shape", "line") && flag(o, "curb")) {
            Json *curb = quantity(rows, cat, "curb-6", "Concrete curb, 6\" (installed)", "lf",
                                  2 * site_run_length(o) / 12);
            rate(curb, 22);
            cost_ref(curb, o);
        }
    }
    EACH (fences, i) {
        Json *o = at(fences, i);
        if (!includes_item(scope, o))
            continue;
        const char *style = text(o, "style");
        Json *type = get(property(app.lib.data, "site.styles"), style);
        FenceLayout f = fence_layout(o);
        double cost = SAME(style, "picket")         ? 30
                      : SAME(style, "horizontal")   ? 55
                      : SAME(style, "split-rail")   ? 18
                      : SAME(style, "chain-link")   ? 20
                      : SAME(style, "wrought-iron") ? 60
                                                    : 38;
        char label[112];
        snprintf(label, sizeof label, "%s", value(type, "label", style));
        for (char *q = label; *q; q++)
            *q = (char)tolower((unsigned char)*q);
        snprintf(code, sizeof code, "fence-%s", style);
        Json *line = quantity(rows, cat, code, label, "lf", f.length / 12);
        rate(line, cost);
        if (line) {
            setnum(line, "posts", num(line, "posts") + f.n);
            setnum(line, "height", fmax(num(line, "height"), num(o, "height")));
            setstr(line, "style", label);
            cost_ref(line, o);
        }
        snprintf(code, sizeof code, "fence-gate-%s", style);
        snprintf(name, sizeof name, "Gate (%s, installed)", label);
        Json *gate = quantity(rows, cat, code, name, "ea", count(get(o, "gates")));
        rate(gate, 350);
        cost_ref(gate, o);
        free_fence(&f);
    }
    TerrainField *field = terrain && count(walls) ? terrain_field(p) : NULL;
    EACH (walls, i) {
        Json *o = at(walls, i);
        bool selected = includes_item(scope, o), retaining = is(o, "kind", "retaining");
        if (!selected && !(terrain && retaining))
            continue;
        double run = site_run_length(o);
        Json *r;
        if (is(o, "kind", "curb")) {
            r = quantity(rows, cat, "curb-landscape", "Landscape curb, concrete (installed)", "lf", run / 12);
            rate(r, 18);
        } else {
            double sf = terrain_wall(NULL, field, o, grade_height(p)) / 144;
            if (!selected)
                sf = round(sf * 100) / 100 -
                     round(terrain_wall(NULL, NULL, o, grade_height(p)) / 144 * 100) / 100;
            if (retaining)
                r = quantity(rows, cat, "retaining-wall", "Retaining wall", "sf", sf);
            else {
                r = quantity(rows, cat, "terrain-wall", "Terrain Wall, concrete (installed)", "sf", sf);
                rate(r, 32);
            }
            if (r)
                setnum(r, "run", num(r, "run") + run);
        }
        cost_ref(r, o);
    }
    terrain_free(field);
    if (terrain) {
        Bounds b = site_bounds(p);
        V wh = sub(b.hi, b.lo);
        double area = count(get(t, "perimeter")) >= 3 ? polygon_area(get(t, "perimeter")) : wh.x * wh.y;
        Json *loops = site_footprints(p);
        EACH (loops, i)
            area -= polygon_area(at(loops, i));
        drop(loops);
        rate(quantity(rows, cat, "grading-rough", "Rough grading", "sf", area / 144), .6);
        Json *soil =
            quantity(rows, cat, "topsoil-4in", "Topsoil, 4\"", "cy", (area - covered) * 4 * 1.1 / 46656);
        if (soil)
            setstr(soil, "notes", "Includes 10% settlement");
        quantity(rows, cat, "lawn-sod", "Sod / seeded lawn", "sf", (area - covered) / 144);
    }
    for (int i = count(rows) - 1; i >= start; i--) {
        landscape_description(p, at(rows, i));
        if (num(at(rows, i), "qty") <= 0)
            remove_at(rows, i);
    }
}
static void run_cost(Json *p, Json *rows, Json *o, int tees) {
    Json *info = run_info(o), *mat = run_material(o);
    bool duct = is(info, "family", "duct"),
         rect = duct && is(o, "shape", "rect") && !is(o, "kind", "flex-duct");
    const char *cat = duct ? "HVAC" : "Plumbing", *material = text(mat, "label");
    double size = num(o, "size"), height = number(o, "ductHeight", 8);
    if (!info || !mat || size <= 0)
        return;
    double scale = rect ? (run_width(o) + height) / 14 : duct ? size / 6 : pow(size / .5, .85);
    char nominal[64], display[80], name[512], raw[320], legacy[320], code[320], fitting[384];
    run_size(o, false, display);
    if (rect)
        snprintf(nominal, sizeof nominal, "%.6gx%.6g", run_width(o), height);
    else
        snprintf(nominal, sizeof nominal, "%.6g", size);
    if (duct) {
        snprintf(raw, sizeof raw, "duct|%s|%s", id(info), display);
        cost_code(code, sizeof code, raw);
        char title[128];
        snprintf(title, sizeof title, "%s", text(info, "title"));
        for (char *s = title; *s; s++)
            *s = (char)tolower((unsigned char)*s);
        snprintf(name, sizeof name, "%s %s (%s)", display, title, material);
        snprintf(legacy, sizeof legacy, "duct-%s-%s-%s", id(info), id(mat), nominal);
    } else {
        snprintf(code, sizeof code, "pipe-%s-%s-%s", id(info), id(mat), nominal);
        snprintf(name, sizeof name, "%s %s pipe - %s", display, material, text(info, "label"));
        snprintf(legacy, sizeof legacy, "pipe-%s-%.4g", id(info), size);
    }
    Json *line = quantity(rows, cat, code, name, "lf", run_length(p, o) / 12);
    if (line) {
        setbool(line, "roundRun", true);
        cost_alias(line, legacy);
        if (duct) {
            snprintf(legacy, sizeof legacy, "duct-%s-%.4g", id(info), size);
            setstr(line, "olderCode", legacy);
        }
        cost_ref(line, o);
        rate(line, round(num(mat, "costPerFt") * scale * 100) / 100);
    }
    snprintf(legacy, sizeof legacy, "elbow-%s-%s", id(mat), nominal);
    if (duct) {
        snprintf(fitting, sizeof fitting, "%s-elbow", code);
        snprintf(name, sizeof name, "%s duct elbow", display);
    } else {
        strcpy(fitting, legacy);
        snprintf(name, sizeof name, "%s %s 90° elbow - %s", display, material, text(info, "label"));
    }
    Json *elbow = quantity(rows, cat, fitting, name, "ea", run_elbows(o));
    cost_alias(elbow, legacy);
    cost_ref(elbow, o);
    rate(elbow, round((duct ? (rect ? 22 : 9) * scale : 1.6 * pow(size / .5, 1.1)) * 100) / 100);
    snprintf(legacy, sizeof legacy, "tee-%s-%s", id(mat), nominal);
    if (duct) {
        snprintf(raw, sizeof raw, "duct-tee-%s", display);
        cost_code(fitting, sizeof fitting, raw);
        snprintf(name, sizeof name, "%s duct takeoff / tee", display);
    } else {
        strcpy(fitting, legacy);
        snprintf(name, sizeof name, "%s %s tee", display, material);
    }
    Json *tee = quantity(rows, cat, fitting, name, "ea", tees);
    cost_alias(tee, legacy);
    cost_ref(tee, o);
    rate(tee, duct ? 14 : round(240 * pow(size / .5, 1.1)) / 100);
}
static void other_lines(Json *p, Json *rows, const char *level) {
    const char *groups[] = {"objects", "roofPlanes", "stairs", "beams", "mepRuns", "decks", "slabs"};
    double steep = 0, low = 0, wrap = 0, soffit = 0;
    bool gravel = false;
    roof_supplies(p, rows, level);
    cabinet_takeoff(p, rows, level);
    Json *plants = plant_schedule(p, level, true);
    EACH (plants, j) {
        Json *line = at(plants, j), *sp = get(get(get(app.lib.data, "items"), id(line)), "plant");
        char label[384];
        snprintf(label, sizeof label, "%s (%s)", text(sp, "name"), text(sp, "botanical"));
        Json *row = quantity(rows, "Landscaping", line->key, label, "ea", num(line, "qty"));
        rate(row, num(line, "price"));
        if (row)
            setstr(row, "notes", text(get(app.lib.data, "plantTypes"), text(sp, "type")));
    }
    drop(plants);
    unsigned char *junctions = run_junctions(p, level);
    for (int k = 0; k < COUNT(groups); k++) {
        Json *a = get(p, groups[k]);
        EACH (a, i) {
            Json *o = at(a, i);
            if (level && !is(o, "levelId", level))
                continue;
            char code[256], name[256];
            switch (k) {
            case 0: {
                if (cabinet_type(o))
                    break;
                Json *item = definition(app.lib, o), *cost = get(item, "price");
                if (get(item, "plant") || get(item, "electrical"))
                    break;
                const char *cat = text(item, "category");
                if (get(item, "fx")) {
                    Json *fx = get(item, "fx");
                    const char *category = is(fx, "kind", "Appliance")  ? "Appliance"
                                           : is(fx, "kind", "Lighting") ? "Electrical"
                                                                        : "Fixtures";
                    Json *line = quantity(rows, category, id(item), text(item, "name"), "ea", 1);
                    cost_ref(line, o);
                    rate(line, num(fx, "cost"));
                    if (line)
                        setstr(line, "notes", text(fx, "spec"));
                    break;
                }
                if (get(item, "mep")) {
                    equipment_cost(rows, o, item);
                    break;
                }
                if (structure_kind(o) == 2) {
                    soffit += fmax(num(o, "width"), num(o, "depth"));
                    break;
                }
                if (structure_kind(o) == 1) {
                    const char *key = text(o, "catalogId");
                    double cost0 = SAME(key, "col-square-post") ? 48
                                   : SAME(key, "col-round")     ? 185
                                   : SAME(key, "col-craftsman") ? 340
                                   : SAME(key, "col-tuscan")    ? 420
                                                                : 150;
                    char height[64];
                    plan_length(height, num(o, "height"), p);
                    format_utf8(name, sizeof name, "%.164s, %s tall", value(item, "name", "Column"), height);
                    format_utf8(code, sizeof code, "column-%.204s", key);
                    rate(quantity(rows, "Structure", code, name, "ea", 1), cost0);
                    break;
                }
                format_utf8(name, sizeof name, "%.*s", (int)clamp((double)strcspn(cat, "/"), 0, 240), cat);
                if (SAME(name, "Shapes"))
                    continue;
                snprintf(code, sizeof code, "object/%s", text(o, "catalogId"));
                Json *r = quantity(rows, *name ? name : "Objects", code,
                                   value(item, "name", text(o, "catalogId")), "ea", 1);
                cost_ref(r, o);
                if (r && cost) {
                    rate(r, num(cost, "unitCost"));
                    setnum(r, "labor", num(cost, "labor"));
                }
                break;
            }
            case 1: {
                double pitch = num(o, "pitch");
                double sq = roof_footprint_area(o) * hypot(1, pitch / 12) / 14400 * 1.1;
                if (pitch < 2) {
                    low += sq;
                    gravel |= is(o, "material", "roof-gravel");
                } else
                    steep += sq;
                break;
            }
            case 2: {
                StringerCost cost = {0};
                StairLayout layout = stair_layout(p, o, count_stringers, &cost);
                RailList list = {0};
                stair_rails(p, o, &list);
                rail_cost(rows, &list, false);
                if (layout.risers > 0) {
                    int n = is(o, "stringers", "center") ? 1 : num(o, "width") > 30 ? 3 : 2;
                    Json *r = quantity(rows, "Framing", "stair-stringer-2x12", "Stair stringer, 2x12", "ea",
                                       n * cost.runs);
                    if (r) {
                        rate(r, 38);
                        setnum(r, "length", num(r, "length") + cost.length * n / 12);
                        char note[80];
                        snprintf(note, sizeof note, "%.1f lf total", num(r, "length"));
                        setstr(r, "notes", note);
                    }
                    if (!is(o, "stringers", "center") && !is(o, "stringers", "open"))
                        rate(quantity(rows, "Interior Trim", "stair-skirt", "Stair skirt board", "lf",
                                      cost.length / 6),
                             6);
                    if (!flag(o, "openRisers"))
                        rate(quantity(rows, "Interior Trim", "stair-riser", "Primed stair riser", "ea",
                                      layout.risers),
                             14);
                    rate(quantity(rows, "Interior Trim", "stair-tread-oak", "Oak stair tread", "ea",
                                  layout.treads),
                         48);
                }
                rate(quantity(rows, "Framing", "stair-landing-framing", "Stair landing framing", "sf",
                              layout.landing_area / 144),
                     9);
                rate(quantity(rows, "Framing", "ramp", "Ramp", "sf", layout.ramp_area / 144), 16);
                break;
            }
            case 3: {
                double d = num(o, "depth"), plies = num(o, "plies");
                int size = beam_size(o);
                double price[] = {.7, 1.05, 1.35, 1.75, 2.4};
                if (size)
                    snprintf(code, sizeof code, "beam-%.0f-2x%d", plies, size);
                else
                    snprintf(code, sizeof code, "beam-%.6gx%.6g", num(o, "width"), d);
                beam_label(o, false, name);
                rate(quantity(rows, "Framing", code, name, "lf", ceil(length(vec(o)) / 12 - 1e-6)),
                     size ? plies * price[size / 2 - 2] : round(num(o, "width") * d * 7.5) / 100);
                if (is(o, "material", "drywall"))
                    wrap += length(vec(o)) * (num(o, "width") + 2 * d) / 144;
                break;
            }
            case 4:
                run_cost(p, rows, o, tee_count(junctions[i]));
                break;
            case 5:
                deck_cost(p, rows, deck_layout(p, o, NULL, -1));
                break;
            case 6:
                base_cost(rows, o, "concrete-slab-custom", "Concrete, slabs and slab footings", "cy",
                          slab_volume(p, o) / 46656, 150);
                break;
            }
        }
    }
    free(junctions);
    EACH (rows, k) {
        Json *r = at(rows, k);
        if (flag(r, "roundRun")) {
            setnum(r, "qty", ceil(num(r, "qty") * 10 - 1e-9) / 10);
            unset(r, "roundRun");
        }
    }
    rate(quantity(rows, "Drywall", "drywall-beam-wrap", "Drywall wrap on beams", "sf", ceil(wrap)), 2.6);
    rate(quantity(rows, "Drywall", "soffit-drywall", "Framed drywall soffit", "lf", ceil(soffit / 12)), 24);
    rate(quantity(rows, "Roofing", "roofing-sq", "Roofing incl. 10% waste", "sq",
                  round(ceil(steep * 3 - 1e-7) * 100 / 3) / 100),
         135);
    rate(quantity(rows, "Roofing", "roof-underlayment-sq", "Synthetic underlayment incl. 10% waste", "sq",
                  round(ceil(steep * 3 - 1e-7) * 100 / 3) / 100),
         28);
    rate(quantity(rows, "Roofing", "roofing-low-slope-sq",
                  gravel ? "Built-up gravel roofing incl. 10% waste" : "Low slope roofing incl. 10% waste",
                  "sq", round(ceil(low * 3 - 1e-7) * 100 / 3) / 100),
         gravel ? 260 : 190);
}

void line_amounts(Json *r) {
    double n = num(r, "qty") + num(r, "extra"), mat = n * num(r, "unitCost"),
           markup = mat * num(r, "markup") / 100, labor = n * num(r, "labor"),
           equipment = n * num(r, "equipment");
    setnum(r, "material", mat);
    setnum(r, "markupAmount", markup);
    setnum(r, "laborAmount", labor);
    setnum(r, "equipmentAmount", equipment);
    setnum(r, "subtotal", mat + markup + labor + equipment);
}

static const char *const categories[] = {
    "Subfloor",    "Framing",     "Roofing",    "Siding",   "Insulation",    "Wallboard",
    "Flooring",    "Foundation",  "Doors",      "Windows",  "Cabinets",      "Appliance",
    "Fixtures",    "Furniture",   "Electrical", "Hardware", "Interior Trim", "Exterior Trim",
    "Decks-Walks", "Landscaping", "Masonry",    "General"};
const char *cost_category(int index) {
    return index >= 0 && index < COUNT(categories) ? categories[index] : NULL;
}
static int category_index(const char *s) {
    for (int i = 0; i < COUNT(categories); ++i)
        if (!_stricmp(s, categories[i]))
            return i;
    return COUNT(categories) - 1;
}
static void classify_line(Json *r) {
    const char *s = text(r, "category"), *code = text(r, "code");
    const char *mapped = categories[category_index(s)];
    const char *const aliases[][2] = {
        {"Appliances", "Appliance"},   {"Lighting", "Electrical"}, {"Plumbing", "Fixtures"},
        {"HVAC", "Fixtures"},          {"Mechanical", "Fixtures"}, {"Fireplaces", "Fixtures"},
        {"Drywall", "Wallboard"},      {"Structure", "Framing"},   {"Stairs", "Framing"},
        {"Railings", "Framing"},       {"Sheathing", "Siding"},    {"Countertops", "Cabinets"},
        {"Decor", "Furniture"},        {"Outdoor", "Furniture"},   {"Decks", "Decks-Walks"},
        {"Decking", "Decks-Walks"},    {"Site", "Landscaping"},    {"Plants", "Landscaping"},
        {"Moldings", "Interior Trim"}, {"Trim", "Interior Trim"}};
    for (int k = 0; k < COUNT(aliases); k++)
        if (!_stricmp(s, aliases[k][0]))
            mapped = aliases[k][1];
    if (SAME(s, "Framing") && !prefix(code, "joist-pt")) {
        const char *floor_codes[] = {"joist", "cj", "fhdr", "rim", "block"};
        const char *roof_codes[] = {"truss", "rafter", "ridge", "hip", "valley", "ctie", "subfascia"};
        for (int k = 0; k < COUNT(floor_codes); ++k)
            if (prefix(code, floor_codes[k]))
                mapped = "Subfloor";
        for (int k = 0; k < COUNT(roof_codes); ++k)
            if (prefix(code, roof_codes[k]))
                mapped = "Roofing";
    }
    if (!SAME(s, mapped)) {
        setstr(r, "subcategory", s);
        setstr(r, "category", mapped);
    }
}
static void price_line(Json *p, Json *r, bool catalog) {
    Json *s = catalog ? NULL : get(p, "estimateSettings"), *costs = catalog ? NULL : get(p, "costs"),
         *master = catalog ? NULL : get(app.prefs, "estimatingMasterList");
    const char *code = text(r, "code"), *unit = text(r, "unit");
    bool manual = get(r, "manualIndex") != NULL;
    Json *entry = manual ? NULL : lookup(costs, code, NULL, NULL), *exact = manual ? NULL : get(costs, code);
    if (!exact && !manual && get(r, "legacyCode")) {
        Json *legacy = get(costs, text(r, "legacyCode"));
        if (!legacy && get(r, "olderCode"))
            legacy = get(costs, text(r, "olderCode"));
        if (legacy)
            entry = exact = legacy;
    }
    Json *shared = manual ? NULL : lookup(master, code, NULL, NULL),
         *shared_exact = manual ? NULL : get(master, code);
    if (!shared_exact && !manual && get(r, "legacyCode")) {
        Json *old = get(master, text(r, "legacyCode"));
        if (!old && get(r, "olderCode"))
            old = get(master, text(r, "olderCode"));
        if (old)
            shared = shared_exact = old;
    }
    Json *base = manual ? NULL : lookup(get(app.lib.data, "prices"), code, unit, text(r, "description"));
    const char *fields[] = {"unitCost", "labor", "equipment", "markup", "waste"};
    const char *source = manual                                      ? "Manual"
                         : isfinite(number(entry, "unitCost", NAN))  ? "Plan"
                         : isfinite(number(shared, "unitCost", NAN)) ? "Master"
                         : isfinite(number(r, "unitCost", NAN))      ? "Item"
                         : base                                      ? "Built-in"
                                                                     : "Missing";
    setstr(r, "source", source);
    if (entry)
        setstr(r, "overrideKey", entry->key);
    if (shared)
        setstr(r, "masterKey", shared->key);
    if (!manual)
        classify_line(r);
    for (int i = 0; i < COUNT(fields); ++i) {
        const char *k = fields[i];
        double initial = i == 3 ? setting(s, "markup", 0, -100, 1000) : num(base, k);
        double n = number(entry, k, number(shared, k, number(r, k, initial)));
        setnum(r, k, n);
    }
    if (SAME(source, "Missing") ||
        (manual && !get(at(get(p, "materialsListRows"), (int)num(r, "manualIndex")), "unitCost")))
        setbool(r, "missing", true);
    double qty = num(r, "qty"), extra = manual ? num(r, "extra") : qty * num(r, "waste") / 100;
    if (!manual && SAME(unit, "ea")) {
        qty = ceil(qty - 1e-6);
        extra = ceil(extra - 1e-6);
    }
    if (get(exact, "extra")) {
        extra = fmax(0, number(exact, "extra", extra));
        if (SAME(unit, "ea"))
            extra = round(extra);
    }
    setnum(r, "qty", qty);
    setnum(r, "extra", extra);
    const char *keys[] = {"descriptionEdit", "category", "subcategory", "label", "supplier",
                          "manufacturer",    "sku",      "size",        "notes"};
    for (int i = 0; i < COUNT(keys); ++i) {
        const char *k = keys[i], *v = value(exact, k, i >= 4 ? text(shared_exact, k) : "");
        if (*v)
            setstr(r, i ? k : "description", v);
    }
    line_amounts(r);
}
void list_summary(Json *report, double tax) {
    Json *rows = get(report, "rows");
    const char *keys[] = {"material", "markupAmount", "laborAmount", "equipmentAmount", "subtotal"};
    double total[COUNT(keys)] = {0};
    int missing = 0;
    EACH (rows, i) {
        Json *r = at(rows, i);
        if (flag(r, "missing"))
            ++missing;
        for (int j = 0; j < COUNT(keys); ++j)
            total[j] += num(r, keys[j]);
    }
    for (int j = 0; j < COUNT(keys); ++j) {
        if (!isfinite(total[j]))
            setbool(report, "limited", true);
        setnum(report, keys[j], total[j]);
    }
    setnum(report, "missing", missing);
    setnum(report, "taxRate", tax);
    setnum(report, "tax", total[0] * tax / 100);
    setnum(report, "total", num(report, "subtotal") + num(report, "tax"));
    if (!isfinite(num(report, "total")))
        setbool(report, "limited", true);
}
static int category_order(const void *x, const void *y) {
    Json *a = *(Json *const *)x, *b = *(Json *const *)y;
    int c = category_index(text(a, "category")) - category_index(text(b, "category"));
    if (!c)
        c = _stricmp(text(a, "category"), text(b, "category"));
    return c ? c : _stricmp(text(a, "description"), text(b, "description"));
}

static double board_rate(const Lumber *stock, double inches) {
    return round(100 * (stock->nominal ? stock->nominal * 2 * inches * 1.15 / 144 : inches * 3.4 / 12)) / 100;
}
static int stock_length(double length0, int min, int max, double *pieces) {
    *pieces = fmax(1, ceil((length0 - .01) / (max * 12.)));
    return (int)clamp(ceil((length0 / *pieces - .01) / 24) * 2, min, max);
}
typedef struct {
    const char *role, *code, *description;
    int board;
} Takeoff;
static const Takeoff timber_items[] = {{"stud", "stud", "stud", -1},
                                       {"end-stud", "stud", "stud", -1},
                                       {"corner-stud", "stud", "stud", -1},
                                       {"king", "stud", "stud", -1},
                                       {"jack", "stud", "stud", -1},
                                       {"cripple", "cripple", "stud", 1},
                                       {"bottom-plate", "plate", "plate", 16},
                                       {"top-plate", "plate", "plate", 16},
                                       {"rough-sill", "plate", "plate", 16},
                                       {"floor-joist", "joist", "floor joist"},
                                       {"trimmer-joist", "joist", "floor joist"},
                                       {"hole-header", "fhdr", "floor header"},
                                       {"rim-joist", "rim", "rim board", 16},
                                       {"blocking", "block", "blocking", 8},
                                       {"ceiling-joist", "cj", "ceiling joist"},
                                       {"rafter", "rafter", "rafter"},
                                       {"roof-beam", "rbeam", "roof beam ply"},
                                       {"lookout", "lookout", "lookout", 8},
                                       {"general-framing", "gen", "framing"},
                                       {"ridge", "ridge", "ridge board"},
                                       {"hip", "hip", "hip rafter"},
                                       {"valley", "valley", "valley rafter"},
                                       {"collar-tie", "ctie", "collar tie"},
                                       {"subfascia", "subfascia", "subfascia", 16}};
static void takeoff_member(Json *rows, const Timber *m) {
    double len = timber_length(m), pieces = 1;
    const Lumber *stock = lumber(m->size);
    char code[128], name[160];
    if (m->span > 0 && m->label[0]) {
        strcpy(code, "truss-");
        size_t j = 6;
        for (const unsigned char *x = (const unsigned char *)m->label; *x && j + 1 < sizeof code; x++) {
            if (isalnum(*x))
                code[j++] = (char)tolower(*x);
            else if (code[j - 1] != '-')
                code[j++] = '-';
        }
        code[j] = 0;
        rate(quantity(rows, "Framing", code, m->label, "ea", 1), round(m->span * 50) / 100);
        return;
    }
    int ft = stock_length(len, 8, stock->nominal ? 20 : 48, &pieces);
    if (SAME(m->role, "header")) {
        int n = m->plies > 0 ? m->plies : 1;
        ft = stock_length(len, 4, 20, &pieces);
        snprintf(code, sizeof code, "hdr-%d-%s-%d", n, stock->size, ft);
        snprintf(name, sizeof name, "%d-%s header, %d'", n, stock->size, ft);
        rate(quantity(rows, "Framing", code, name, "ea", pieces / n), board_rate(stock, ft * 12.) * n);
        return;
    }
    for (int i = 0; i < COUNT(timber_items); i++) {
        Takeoff item = timber_items[i];
        if (!SAME(m->role, item.role))
            continue;
        if (item.board < 0) {
            for (int k = 0; k < 3; k++) {
                double length0 = 92.625 + k * 12;
                if (len > length0 + .01)
                    continue;
                snprintf(code, sizeof code, "stud-%s-pc%d", stock->size, k + 8);
                snprintf(name, sizeof name, "%s stud, %d 5/8\" precut", stock->size, 92 + 12 * k);
                rate(quantity(rows, "Framing", code, name, "ea", 1), board_rate(stock, length0));
                return;
            }
        }
        if (item.board > 0) {
            ft = item.board;
            if (ft == 1) {
                snprintf(code, sizeof code, "cripple-%s", stock->size);
                snprintf(name, sizeof name, "%s stud, 92 5/8\" precut (cripples)", stock->size);
            } else {
                snprintf(code, sizeof code, "%s-%s-%d", item.code, stock->size, ft);
                snprintf(name, sizeof name, "%s %s, %d'", stock_label(stock), item.description, ft);
            }
            double inches = ft == 1 ? 92.625 : ft * 12.;
            Json *r = quantity(rows, "Framing", code, name, "ea", len / inches);
            if (r) {
                char note[72];
                snprintf(note, sizeof note, "%.0f lf%s", num(r, "qty") * inches / 12,
                         ft == 1 ? " of cripples" : "");
                setstr(r, "notes", note);
                rate(r, board_rate(stock, inches));
            }
            return;
        }
        snprintf(code, sizeof code, "%s-%s-%d", item.code, stock->size, ft);
        snprintf(name, sizeof name, "%s %s, %d'", stock_label(stock), item.description, ft);
        if (SAME(item.role, "roof-beam"))
            pieces *= fmax(1, m->plies);
        rate(quantity(rows, "Framing", code, name, "ea", pieces), board_rate(stock, ft * 12.));
        return;
    }
}
static void frame_costs(Json *report, Json *p, const char *level, bool by_floor, const HouseFrame *frame) {
    HouseFrame f = frame ? *frame : build_frame(p, FRAME_EVERY, false, NULL);
    Json *rows = get(report, "rows");
    if (f.limited)
        setbool(report, "limited", true);
    Json *orders = by_floor && !level ? node(OBJECT) : NULL;
    for (int i = 0; i < f.n; i++) {
        Timber *m = f.items + i;
        Json *l = m->parent && (m->group == FRAME_FLOOR || m->group == FRAME_CEILING) ? m->parent : m->level;
        if (!level || SAME(id(l), level))
            takeoff_member(orders ? ensure(orders, id(l), OBJECT) : rows, m);
    }
    /* Each floor orders its own full boards and sheets. A fractional
       length of a rim board on one floor cannot finish another floor. */
    EACH (orders, k) {
        Json *floor_rows = at(orders, k);
        if (count(floor_rows) >= MAX_LINES)
            setbool(report, "limited", true);
        EACH (floor_rows, j) {
            Json *entry = at(floor_rows, j);
            double qty = ceil(num(entry, "qty") - 1e-6);
            Json *line = get(rows, entry->key);
            if (line)
                setnum(line, "qty", num(line, "qty") + qty);
            else if (count(rows) < MAX_LINES) {
                setnum(entry, "qty", qty);
                put(rows, entry->key, copy(entry));
            }
        }
    }
    drop(orders);
    double floor_sf = f.subfloor / 144, roof_sf = f.sheathing / 144;
    if (level) {
        floor_sf = roof_sf = 0;
        Json *levels = get(p, "levels");
        EACH (levels, i)
            if (i < COUNT(f.areas) && is(at(levels, i), "id", level)) {
                floor_sf = f.areas[i].subfloor / 144;
                roof_sf = f.areas[i].sheathing / 144;
                break;
            }
    }
    for (int pass = 0; pass < 2; pass++) {
        double area = pass ? roof_sf : floor_sf;
        if (area <= 1)
            continue;
        double qty = ceil(area * (pass ? 1.1 : 1.08) / 32);
        if (!pass && by_floor && !level && count(get(p, "levels")) <= COUNT(f.areas)) {
            qty = 0;
            for (int k = 0; k < COUNT(f.areas); k++)
                if (f.areas[k].subfloor > 144)
                    qty += ceil(f.areas[k].subfloor / 144 * 1.08 / 32);
        }
        Json *r = quantity(
            rows, pass ? "Roofing" : "Subfloor", pass ? "roof-sheathing-osb-7-16" : "subfloor-osb-3-4",
            pass ? "7/16\" OSB roof sheathing, 4x8 sheet" : "3/4\" T&G OSB subfloor, 4x8 sheet", "ea", qty);
        if (r) {
            char label[48];
            snprintf(label, sizeof label, "%.0f sf", area);
            setstr(r, "notes", label);
            rate(r, pass ? 16 : 38);
        }
    }
    if (!frame)
        free_frame(&f);
}
/* Use the real floor topology for finishes, even when only one face is
   selected. A shared wall can border several rooms on the same side. */
static bool includes_item(Json *scope, Json *o) {
    if (!scope)
        return true;
    const char *key = id(o);
    if (!*key)
        return false;
    return is(scope, "kind", "room") ? is(scope, "roomId", key) : find_id(get(scope, "refs"), key) != NULL;
}
bool selected_room_walls(Json *scope, const Faces *faces, int room) {
    if (!is(scope, "kind", "selection") || room < 0 || room >= faces->n)
        return false;
    Room r = faces->room[room];
    if (!r.edges || r.n < 3 || count(get(scope, "refs")) < 3)
        return false;
    for (int i = 0; i < r.n; i++)
        if (!includes_item(scope, faces->edge[r.edges[i] / 2].wall))
            return false;
    return true;
}
static double paint_span_area(Json *wall, Json *openings, WallFinishSpan *parts, int n, int index,
                              double bottom, double top) {
    WallFinishSpan face = parts[index];
    double width = face.to - face.from, area = width * (top - bottom);
    if (width <= 0 || area <= 0)
        return 0;
    EACH (openings, i) {
        Json *o = at(openings, i);
        if (!is(o, "wallId", id(wall)))
            continue;
        double x = num(o, "offset"), sill = num(o, "sill");
        if (x > face.stop + 1e-6 || (face.start > 1e-6 && x <= face.start + 1e-6))
            continue;
        /* A branch can leave several pieces on one side of a stretch. An
           opening is charged once, to the piece containing its center. */
        int chosen = -1;
        for (int k = 0; k < n; k++) {
            WallFinishSpan f = parts[k];
            if (f.edge != face.edge || f.left != face.left)
                continue;
            if (chosen < 0)
                chosen = k;
            if (x >= f.from && x <= f.to) {
                chosen = k;
                break;
            }
        }
        if (chosen == index)
            area -=
                fmin(width, num(o, "width")) * fmax(0, fmin(sill + num(o, "height"), top) - fmax(bottom, sill));
    }
    return fmax(0, area) / 144;
}
typedef struct {
    Json *plan, *ceilings;
    double facing, interior;
    double floor_area, other_floor_area;
} FinishRooms;

/* A shared wall can adjoin several rooms along its length. Recreate only
   the stretches that touch a selected room so layer joins stay local. */
static void finish_piece(FinishRooms *room, Json *p, Json *w, double a, double b, bool first) {
    if (b <= a + .001)
        return;
    Json *walls = ensure(room->plan, "walls", ARRAY), *ops = ensure(room->plan, "openings", ARRAY);
    Json *piece = push(walls, node(OBJECT));
    const char *keys[] = {"levelId", "thickness",     "kind", "typeId",
                          "extSide", "reverseLayers", "pony", "mainLayer"};
    for (int i = 0; i < COUNT(keys); i++)
        if (get(w, keys[i]))
            put(piece, keys[i], copy(get(w, keys[i])));
    char key[40];
    snprintf(key, sizeof key, "face-%d", count(walls));
    setstr(piece, "id", key);
    V u = unit(vec(w)), origin = pt(w, "a");
    setpt(piece, "a", add(origin, mul(u, a)));
    setpt(piece, "b", add(origin, mul(u, b)));
    double h = wall_top(w, a), end = wall_top(w, b);
    setnum(piece, "height", h);
    if (fabs(end - h) > .01)
        setnum(piece, "heightB", end);
    Json *openings = get(p, "openings");
    EACH (openings, i) {
        Json *o = at(openings, i);
        double x = num(o, "offset");
        if (!is(o, "wallId", id(w)) || x < a - 1e-6 || x > b + 1e-6 || (!first && x <= a + 1e-6))
            continue;
        Json *cut = push(ops, node(OBJECT));
        setstr(cut, "wallId", key);
        setnum(cut, "offset", x - a);
        setnum(cut, "sill", num(o, "sill"));
        setnum(cut, "height", num(o, "height"));
        setnum(cut, "width", num(o, "width"));
    }
}
static void finish_sheets(FinishRooms *room, Json *p, Json *rows, Json *scope) {
    if (!room->plan || room->facing <= 0 || room->interior <= 0)
        return;
    Json *parts = node(OBJECT), *walls = get(room->plan, "walls");
    if (get(p, "wallTypes"))
        put(room->plan, "wallTypes", copy(get(p, "wallTypes")));
    WallIndex *index = wall_index(walls);
    EACH (walls, i) {
        Json *w = at(walls, i);
        WallTakeoff cost = {p, parts, w};
        measure_wall_layers(room->plan, nearby_walls(index, w), w, measure_layer, &cost);
    }
    free_wall_index(index);
    finish_wall_counts(parts);
    EACH (parts, i) {
        Json *line = at(parts, i);
        if (!is(line, "category", "Wallboard"))
            continue;
        Json *r = quantity(rows, "Wallboard", text(line, "code"), text(line, "description"), text(line, "unit"),
                           num(line, "qty") * room->facing / room->interior);
        if (!r)
            continue;
        rate(r, num(line, "unitCost"));
        setstr(r, "notes", text(line, "notes"));
        Json *tags = get(p, "roomTags");
        EACH (tags, k)
            if (includes_item(scope, at(tags, k)))
                cost_ref(r, at(tags, k));
    }
    drop(parts);
}
static void room_share(FinishRooms *room, Json *rows, Json *p, Json *scope, Json *w, const Faces *f,
                       WallFinishSpan *spans, int n, Json *level) {
    if (!room->plan || !n)
        return;
    int start = spans[0].edge, last = start;
    for (int k = 1; k < n; k++) {
        if (spans[k].edge < start)
            start = spans[k].edge;
        if (spans[k].edge > last)
            last = spans[k].edge;
    }
    if (start < 0 || last >= f->edges)
        return;
    typedef struct {
        double a, b, selected, area;
    } Share;
    Share *shares = calloc((size_t)(last - start + 1), sizeof *shares);
    if (!shares)
        return;
    for (int k = 0; k < n; k++) {
        WallFinishSpan span = spans[k];
        if (span.room < 0)
            continue;
        Json *tag = f->room[span.room].tag;
        const char *kind = room_kind(app.lib, p, tag);
        if (SAME(kind, "attic") || SAME(kind, "exterior"))
            continue;
        double h = fmin(wall_top(w, span.start), room_wall_height(f, span.room, num(level, "height")));
        double area = paint_span_area(w, get(p, "openings"), spans, n, k, 0, h);
        if (area < 1. / 144)
            continue;
        Share *part = &shares[span.edge - start];
        part->a = span.start;
        part->b = span.stop;
        part->area += area;
        if (includes_item(scope, tag))
            part->selected += area;
    }
    bool typed = count(get(find_id(get(p, "wallTypes"), text(w, "typeId")), "layers")) > 0;
    double previous = -1;
    for (int k = 0; k <= last - start; k++) {
        Share part = shares[k];
        if (part.selected <= 0)
            continue;
        if (typed) {
            room->facing += part.selected;
            room->interior += part.area;
            finish_piece(room, p, w, part.a, part.b, previous < part.a - 1e-6);
            previous = part.b;
        } else {
            cost_ref(quantity(rows, "Wallboard", "drywall", "Wall drywall", "sf", part.selected), w);
        }
    }
    free(shares);
}
/* A room's contribution is the reduction in the combined purchase order.
   This keeps fractional leftovers from adding a sheet to every room. */
static void ceiling_share(FinishRooms *room, Json *tag, RoomMeasure m) {
    if (!room->ceilings || m.ceiling <= 0 || (flag(tag, "foundationAuto") && is(tag, "name", "Garage Slab")))
        return;
    char key[256];
    snprintf(key, sizeof key, "drywall-ceiling-%s", value(get(tag, "ceiling"), "type", "flat"));
    setnum(room->ceilings, key, num(room->ceilings, key) + m.board / 144);
    setnum(room->ceilings, "crown-tray", num(room->ceilings, "crown-tray") + m.crown / 12);
    setnum(room->ceilings, "coffer-beam", num(room->ceilings, "coffer-beam") + m.beams / 12);
}
static double sheets(double area) {
    return area > 144 ? ceil(area * 1.08 / (144 * 32)) : 0;
}
static void subfloor_share(FinishRooms *room, Json *p, int level, const Faces *faces, Json *scope) {
    for (int i = 0; i < faces->n; i++) {
        double area = room_subfloor_area(p, level, faces, i);
        room->floor_area += area;
        if (!includes_item(scope, faces->room[i].tag) || selected_room_walls(scope, faces, i))
            room->other_floor_area += area;
    }
}
static void wall_paint(CostDetails *d, FinishRooms *room, Json *p, Json *rows, Json *neighbors, Json *w,
                       const Faces *f, Json *level, bool below, Json *scope, bool include) {
    if (!carries_region(w) || is(w, "kind", "foundation") || is(w, "kind", "slab-footing"))
        return;
    WallFinishSpan *spans;
    int n = wall_face_spans(neighbors, w, f, &spans);
    if (!include)
        room_share(room, rows, p, scope, w, f, spans, n, level);
    Json *ops = get(p, "openings");
    for (int i = 0; i < n; i++) {
        WallFinishSpan span = spans[i];
        Json *tag = span.room >= 0 ? f->room[span.room].tag : NULL;
        const char *kind = room_kind(app.lib, p, tag);
        bool exterior = span.room < 0 || SAME(kind, "exterior");
        if (SAME(kind, "attic") || (!include && (exterior || !includes_item(scope, tag))))
            continue;
        double top = wall_top(w, span.start), split = num(get(w, "pony"), "height");
        if (exterior)
            top += below ? num(level, "floorThickness") : 0;
        else
            top = fmin(top, room_wall_height(f, span.room, num(level, "height")));
        const char *where = exterior ? "exterior" : "interior";
        for (int pass = 0; pass <= (int)(split > 0); pass++) {
            const char *slot =
                pass ? (span.left ? "lower-left" : "lower-right") : (span.left ? "left" : "right");
            const char *material0 = finish_name(p, w, slot, surface_default(app.lib, p, w, slot));
            char key[300];
            snprintf(key, sizeof key, "%s@%s", slot, span.room < 0 ? "outside" : id(tag));
            const char *mat = finish_name(p, w, key, material0);
            double area = paint_span_area(w, ops, spans, n, i, pass ? 0 : split, pass ? fmin(split, top) : top);
            if (d)
                d->room = exterior ? -1 : span.room;
            if (area >= 1. / 144)
                paint_line(d, p, rows, w, exterior ? NULL : tag, mat, where, area);
        }
    }
    free(spans);
}
static bool in_room(Json *o, Room room, const char *level) {
    if (!is(o, "levelId", level) || *text(o, "wallId"))
        return false;
    const char *points[] = {"at", "p", "position", "center", "centre"};
    Json *v0 = o;
    for (int j = 0; j < COUNT(points) && (!get(v0, "x") || !get(v0, "y")); j++)
        v0 = get(o, points[j]);
    V pos;
    if (get(v0, "x") && get(v0, "y"))
        pos = xy(v0);
    else if (get(o, "a") && get(o, "b"))
        pos = mul(add(pt(o, "a"), pt(o, "b")), .5);
    else {
        const char *keys[] = {"points", "outline", "pts", "polygon", "poly", "path"};
        int n = 0;
        pos = (V){0};
        for (int k = 0; k < COUNT(keys) && !n; k++) {
            Json *a = get(o, keys[k]);
            EACH (a, i) {
                Json *item = at(a, i);
                if (get(item, "x") && get(item, "y")) {
                    pos = add(pos, xy(item));
                    n++;
                }
            }
        }
        if (!n)
            return false;
        pos = mul(pos, 1. / n);
    }
    return inside(pos, room.p, room.n);
}
/* A working plan contains selected entities and hosted children. Exclude
   bulky pictures, snapshots and layouts, which have no bearing on costs. */
static Json *takeoff_subset(Json *p, Json *scope) {
    Json *work = node(OBJECT);
    const char *groups[] = {"walls",
                            "openings",
                            "objects",
                            "roofPlanes",
                            "stairs",
                            "beams",
                            "mepRuns",
                            "decks",
                            "slabs",
                            "piers",
                            "paved",
                            "fences",
                            "terrainWalls",
                            "skylights",
                            "dormers",
                            "countertops",
                            "backsplashes",
                            "framingLines",
                            "framingMembers",
                            "wires",
                            "ceilingPlanes",
                            "cornerTrims",
                            "moldingPolylines",
                            "roomTags"};
    bool by_room = is(scope, "kind", "room");
    Json *tag = by_room ? find_id(get(p, "roomTags"), text(scope, "roomId")) : NULL;
    const char *level = text(tag, "levelId");
    Faces f = tag ? detect(p, level) : (Faces){0};
    int ri = tag ? room_at(&f, pt(tag, "at")) : -1;
    EACH (p, i) {
        Json *item = at(p, i);
        const char *key = item->key;
        if (SAME(key, "materialsLists") || SAME(key, "materialsListRows") || SAME(key, "textures") ||
            SAME(key, "layout") || SAME(key, "framing") || SAME(key, "cameras") || SAME(key, "walkPaths") ||
            SAME(key, "cadBlocks") || SAME(key, "cadBlockDefs") || SAME(key, "annotations") ||
            SAME(key, "cadShapes") || SAME(key, "dimensions") || SAME(key, "cadImports") ||
            SAME(key, "cadData"))
            continue;
        if (SAME(key, "terrain")) {
            bool keep = false;
            Json *refs = get(scope, "refs");
            EACH (refs, j)
                if (is(at(refs, j), "type", "terrain"))
                    keep = true;
            if (!keep)
                continue;
        }
        bool filter = false;
        for (int j = 0; j < COUNT(groups); j++)
            if (SAME(key, groups[j]))
                filter = true;
        if (!filter) {
            put(work, key, copy(item));
            continue;
        }
        Json *arr = put(work, key, node(ARRAY));
        EACH (item, j) {
            Json *o = at(item, j);
            bool include = by_room
                               ? ri >= 0 && !SAME(key, "walls") && !SAME(key, "roomTags") &&

                                     in_room(o, f.room[ri], level)
                               : includes_item(scope, o) ||
                                     (*text(o, "wallId") && find_id(get(scope, "refs"), text(o, "wallId"))) ||
                                     (*text(o, "dormerId") && find_id(get(scope, "refs"), text(o, "dormerId")));
            if (include)
                push(arr, copy(o));
        }
    }
    free_faces(&f);
    return work;
}
/* An opening needs its host to calculate the header, jacks and short
   studs. Compare the same walls with and without those openings. Charge
   only the extra stock. A selected wall already owns its full framing. */
static void opening_frame_costs(Json *report, Json *plan0, Json *work) {
    Json *ops = get(work, "openings"), *walls = get(work, "walls"), *local = NULL;
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (find_id(walls, text(o, "wallId")))
            continue;
        Json *w = host(plan0, o);
        if (!framed_wall(plan0, w))
            continue;
        if (!local) {
            local = node(OBJECT);
            const char *keys[] = {"levels", "settings", "wallTypes"};
            for (int k = 0; k < COUNT(keys); k++)
                if (get(plan0, keys[k]))
                    put(local, keys[k], copy(get(plan0, keys[k])));
        }
        Json *hosts = ensure(local, "walls", ARRAY);
        if (!find_id(hosts, id(w)))
            push(hosts, copy(w));
        push(ensure(local, "openings", ARRAY), copy(o));
    }
    if (!local)
        return;
    Json *with = node(OBJECT), *before = node(OBJECT);
    for (int pass = 0; pass < 2; pass++) {
        if (pass)
            unset(local, "openings");
        HouseFrame frame = build_frame(local, FRAME_WALL, false, NULL);
        if (frame.limited)
            setbool(report, "limited", true);
        for (int i = 0; i < frame.n; i++)
            takeoff_member(pass ? before : with, frame.items + i);
        free_frame(&frame);
    }
    Json *rows = get(report, "rows");
    EACH (with, i) {
        Json *r = at(with, i);
        double diff = ceil(num(r, "qty") - 1e-6) - ceil(num(get(before, r->key), "qty") - 1e-6);
        Json *line = quantity(rows, text(r, "category"), r->key, text(r, "description"), text(r, "unit"), diff);
        if (!line)
            continue;
        rate(line, num(r, "unitCost"));
        EACH (ops, k)
            if (!find_id(walls, text(at(ops, k), "wallId")))
                cost_ref(line, at(ops, k));
    }
    drop(before);
    drop(with);
    drop(local);
}
static Json *calculate(Json *p, const char *level, Json *scope, CostDetails *details, const HouseFrame *frame,
                       bool catalog) {
    Json *report = node(OBJECT), *rows = put(report, "rows", node(OBJECT));
    Json *levels = get(p, "levels"), *walls = get(p, "walls"), *manual = get(p, "materialsListRows");
    Json *base = get(p, "foundation"), *floor1 = site_floor(p);
    bool by_room = is(scope, "kind", "room");
    Json *refs = get(scope, "refs");
    bool has_rooms = by_room;
    Json *enclosed = scope ? node(ARRAY) : NULL;
    bool has_perimeter = false, selected_base = scope && flag(base, "built") && includes_item(scope, base);
    EACH (refs, k)
        if (is(at(refs, k), "type", "room"))
            has_rooms = true;
    WallIndex *index = wall_index(walls);
    FinishRooms room = {0};
    if (has_rooms) {
        room.plan = node(OBJECT);
        room.ceilings = node(OBJECT);
    }
    double slab_area = 0, crawl_area = 0;
    EACH (levels, i) {
        const char *l = id(at(levels, i));
        if (!has_rooms && level && !SAME(level, l))
            continue;
        Faces faces = detect(p, l);
        if (faces.limited)
            setbool(report, "limited", true);
        if (details)
            details->level = at(levels, i);
        object_parts(details, p, scope, &faces);
        RoomMeasure *measures = measure_rooms(app.lib, p, i, &faces);
        for (int j = 0; j < faces.n; j++) {
            Room r = faces.room[j];
            if (has_rooms && !is_platform(p, r.tag))
                ceiling_share(&room, r.tag, measures[j]);
            bool included = includes_item(scope, r.tag), perimeter = selected_room_walls(scope, &faces, j);
            if (perimeter) {
                has_perimeter = true;
                if (r.tag && !included)
                    push(enclosed, copy(r.tag));
            }
            if ((!scope || perimeter || selected_base) && flag(base, "built") && !is(base, "type", "slab")) {
                if (at(levels, i) == floor1 && SAME(room_kind(app.lib, p, r.tag), "garage"))
                    slab_area += fabs(r.area);
                if (is(base, "levelId", l) && !is(r.tag, "name", "Garage Slab")) {
                    if (is(base, "type", "basement"))
                        slab_area += fabs(r.area);
                    else
                        crawl_area += fabs(r.area);
                }
            }
            if (!included && !perimeter)
                continue;
            if (is_platform(p, r.tag)) {
                if (!scope || perimeter)
                    deck_cost(p, rows, deck_layout(p, r.tag, &faces, j));
            } else {
                if (details)
                    details->room = j;
                room_lines(details, p, rows, r, measures[j], !included);
            }
        }
        if (has_rooms)
            subfloor_share(&room, p, i, &faces, scope);
        if (level && !SAME(level, l)) {
            free(measures);
            free_faces(&faces);
            continue;
        }
        EACH (walls, k) {
            Json *w = at(walls, k);
            if (!is(w, "levelId", l))
                continue;
            bool include = includes_item(scope, w) ||
                           (selected_base && flag(w, "foundationAuto") && is(base, "levelId", l));
            Json *neighbors = nearby_walls(index, w);
            wall_paint(details, &room, p, rows, neighbors, w, &faces, at(levels, i), i > 0, scope, include);
            if (!include)
                continue;
            if (is(w, "kind", "deck-railing"))
                deck_cost(p, rows, deck_railing(p, w, &faces));
            else
                wall_lines(p, rows, neighbors, w, &faces);
        }
        Json *ops = get(p, "openings");
        EACH (ops, j) {
            Json *o = at(ops, j), *w = host(p, o);
            if (is(w, "levelId", l) && (includes_item(scope, w) || includes_item(scope, o)))
                opening_costs(rows, w, o, &faces);
        }
        if (!scope) {
            RailList list = {0};
            well_guards(p, i, &faces, &list);
            rail_cost(rows, &list, true);
        }
        free(measures);
        corner_costs(p, at(levels, i), &faces, rows, scope);
        free_faces(&faces);
    }
    finish_wall_counts(rows);
    if (has_rooms)
        rate(quantity(rows, "Subfloor", "subfloor-osb-3-4", "3/4\" T&G OSB subfloor, 4x8 sheet", "ea",
                      sheets(room.floor_area) - sheets(room.other_floor_area)),
             38);
    free_wall_index(index);
    finish_sheets(&room, p, rows, scope);
    drop(room.plan);
    EACH (room.ceilings, k) {
        const char *key = at(room.ceilings, k)->key;
        Json *r = get(rows, key);
        if (!r)
            continue;
        double full = num(room.ceilings, key);
        double qty = ceil(full - 1e-7) - ceil(fmax(0, full - num(r, "qty")) - 1e-7);
        if (qty > 0)
            setnum(r, "qty", qty);
        else
            unset(rows, key);
    }
    drop(room.ceilings);
    Json *all_trim = has_rooms ? molding_totals(p, NULL, NULL) : NULL;
    Json *trim = molding_totals(p, level, scope);
    EACH (trim, i) {
        Json *r = at(trim, i);
        double order = num(r, "order");
        EACH (all_trim, k) {
            Json *total = at(all_trim, k);
            if (!is(total, "code", text(r, "code")) || !is(total, "label", text(r, "label")))
                continue;
            double rest = fmax(0, num(total, "length") - num(r, "length"));
            order = num(total, "order") - ceil(rest / 12 * 1.1 - .000001);
            break;
        }
        Json *line = quantity(rows, "Interior Trim", text(r, "code"), text(r, "label"), "lf", order);
        if (line) {
            rate(line, num(r, "unitCost"));
            setstr(line, "notes", text(r, "hint"));
        }
    }
    drop(all_trim);
    drop(trim);
    Json *work = scope ? takeoff_subset(p, scope) : p;
    EACH (enclosed, i)
        push(ensure(work, "roomTags", ARRAY), copy(at(enclosed, i)));
    drop(enclosed);
    if (!by_room && (!level || SAME(level, id(floor1))))
        selected_landscape(p, rows, scope);
    other_lines(work, rows, level);
    electrical_costs(work, level, report);
    frame_costs(report, work, level, !scope, frame);
    if (is(scope, "kind", "selection"))
        opening_frame_costs(report, p, work);
    Json *posts = get(work, "piers");
    for (int k = 0; k < 2; k++) {
        double volume = 0;
        Json *line = NULL;
        EACH (posts, j) {
            Json *pier = at(posts, j);
            if ((level && !is(pier, "levelId", level)) || is(pier, "shape", "square") != (k != 0))
                continue;
            double w = number(pier, "width", k ? 24 : 12), h = number(pier, "height", k ? 8 : 24);
            volume += (k ? 1 : PI * .25) * w * w * h;
            line = base_cost(rows, pier, k ? "pier-square" : "pier-round", k ? "Square pad" : "Round pier",
                             "ea", 1, k ? 60 : 45);
        }
        if (line) {
            char note[96];
            snprintf(note, sizeof note, "%.1f cy of concrete", ceil(volume / 4665.6 - 1e-8) / 10);
            setstr(line, "notes", note);
        }
    }
    if (!scope || has_perimeter || selected_base)
        foundation_cost(selected_base ? p : work, rows, level, slab_area, crawl_area);
    finish_foundation_counts(rows);
    if (scope)
        drop(work);
    if (!scope && !catalog)
        EACH (manual, i) {
            Json *m = at(manual, i);
            if (m->kind != OBJECT || (level && !is(m, "levelId", level)))
                continue;
            if (count(rows) >= MAX_LINES)
                break;
            char key[40];
            snprintf(key, sizeof key, "#manual%d", i);
            Json *r = put(rows, key, copy(m));
            setnum(r, "manualIndex", i);
        }
    if (count(rows) >= MAX_LINES)
        setbool(report, "limited", true);
    EACH (rows, i) {
        Json *r = at(rows, i);
        const char *lid = get(r, "manualIndex") ? text(r, "levelId")
                          : level               ? level
                          : count(levels) == 1  ? id(at(levels, 0))
                                                : "";
        Json *l = find_id(levels, lid);
        if (l && !get(r, "manualIndex"))
            setstr(r, "levelId", id(l));
        setstr(r, "floor", l ? text(l, "name") : get(r, "manualIndex") ? "" : "All floors");
        if (!get(r, "manualIndex") &&
            (prefix(text(r, "code"), "drywall-ceiling") || is(r, "code", "crown-tray") ||
             is(r, "code", "coffer-beam") || is(r, "code", "trim-corner-board")))
            setnum(r, "qty", ceil(num(r, "qty") - 1e-7));
        price_line(p, r, catalog);
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof *rows->child, category_order);
    list_summary(report, setting(get(p, "estimateSettings"), "taxRate", 0, 0, 100));
    return report;
}

Json *estimate(Json *p, const char *level) {
    return calculate(p, level, NULL, NULL, NULL, false);
}
Json *catalog_estimate(Json *p) {
    return calculate(p, NULL, NULL, NULL, NULL, true);
}

static Json *report_copy(Json *p, Json *src) {
    Json *report = node(OBJECT), *rows = put(report, "rows", node(ARRAY)), *saved = get(src, "rows");
    EACH (saved, i) {
        Json *a = at(saved, i);
        if (a->kind != OBJECT)
            continue;
        if (count(rows) >= MAX_LINES) {
            setbool(report, "limited", true);
            break;
        }
        Json *r = push(rows, copy(a));
        setstr(r, "description", text(a, "item"));
        setstr(r, "source", "Report");
        setnum(r, "reportIndex", i);
        line_amounts(r);
    }
    list_summary(report, setting(get(p, "estimateSettings"), "taxRate", 0, 0, 100));
    return report;
}

typedef struct {
    Json *part;
    double fraction;
    int order;
} OrderFraction;
static int order_fraction(const void *x, const void *y) {
    const OrderFraction *a = x, *b = y;
    double delta = a->fraction - b->fraction;
    return fabs(delta) < 1e-12 ? a->order - b->order : (delta > 0 ? -1 : 1);
}
/* Keep the plan order authoritative. Round whole pieces only after the
   shares are known, with matching fractions awarded in level order. */
static void allocate_order(Json *g, Json *line) {
    int n = count(g);
    if (!n)
        return;
    double total = num(line, "qty"), raw = 0;
    Json *largest = at(g, 0);
    EACH (g, i) {
        Json *part = at(g, i);
        raw += num(part, "qty");
        if (num(part, "qty") > num(largest, "qty"))
            largest = part;
    }
    if (total > raw) {
        setnum(largest, "qty", num(largest, "qty") + total - raw);
        raw = total;
    }
    bool pieces = is(line, "unit", "ea");
    OrderFraction *order = pieces ? resize(NULL, (size_t)n * sizeof *order) : NULL;
    for (int pass = 0; pass < 2; pass++) {
        const char *key = pass ? "extra" : "qty";
        double budget = num(line, key), den = pass ? total : raw, left = budget;
        EACH (g, k) {
            Json *part = at(g, k);
            double q = den > 0 ? budget * num(part, "qty") / den : k == 0 ? budget : 0;
            double given = pieces ? floor(q + 1e-6) : k == n - 1 ? left : q;
            setnum(part, key, given);
            left -= given;
            if (pieces)
                order[k] = (OrderFraction){part, q - given, k};
        }
        if (pieces && left > .5) {
            qsort(order, (size_t)n, sizeof *order, order_fraction);
            for (int k = 0; k < n && left > .5; k++, left--) {
                Json *part = order[k].part;
                setnum(part, key, num(part, key) + 1);
            }
        }
    }
    free(order);
}
static void apply_order(Json *p, Json *r, Json *part) {
    setnum(r, "qty", num(part, "qty"));
    setnum(r, "extra", num(part, "extra"));
    setstr(r, "floor", text(part, "floor"));
    if (*text(part, "levelId"))
        setstr(r, "levelId", text(part, "levelId"));
    if (*text(part, "roomId"))
        setstr(r, "roomId", text(part, "roomId"));
    Json *edit = get(get(p, "costs"), text(r, "code"));
    if (*text(part, "label") && !get(edit, "label"))
        setstr(r, "label", text(part, "label"));
    if (!get(edit, "notes")) {
        if (num(part, "area") > 0)
            paint_note(p, r, num(part, "area"));
        else if (*text(part, "notes"))
            setstr(r, "notes", text(part, "notes"));
    }
    if (get(part, "refs"))
        put(r, "refs", copy(get(part, "refs")));
    line_amounts(r);
}
static Json *floor_orders(Json *p, Json *report, const HouseFrame *frame) {
    Json *levels = get(p, "levels"), *out = node(OBJECT), *rows = get(report, "rows");
    int allocations = 0;
    EACH (levels, k) {
        Json *l = at(levels, k), *part = calculate(p, id(l), NULL, NULL, frame, false),
             *lines = get(part, "rows");
        if (flag(part, "limited"))
            setbool(report, "limited", true);
        EACH (lines, j) {
            Json *line = at(lines, j);
            if (get(line, "manualIndex") || !get(rows, line->key))
                continue;
            if (++allocations > MAX_LINES * 4) {
                setbool(report, "limited", true);
                break;
            }
            Json *g = ensure(out, line->key, ARRAY), *share = push(g, node(OBJECT));
            setstr(share, "levelId", id(l));
            setstr(share, "floor", text(l, "name"));
            setnum(share, "qty", num(line, "qty"));
            if (get(line, "notes"))
                setstr(share, "notes", text(line, "notes"));
            if (get(line, "area"))
                setnum(share, "area", num(line, "area"));
            if (get(line, "refs"))
                put(share, "refs", copy(get(line, "refs")));
        }
        drop(part);
        if (allocations > MAX_LINES * 4)
            break;
    }
    return out;
}
static void describe_floors(Json *line, Json *g) {
    Json *first = NULL, *second = NULL;
    int n = 0;
    EACH (g, k) {
        Json *x = at(g, k);
        if (num(x, "qty") <= 1e-8 && num(x, "extra") <= 1e-8)
            continue;
        if (n == 0)
            first = x;
        if (n == 1)
            second = x;
        n++;
    }
    if (!first)
        return;
    if (n == 1) {
        setstr(line, "floor", text(first, "floor"));
        setstr(line, "levelId", text(first, "levelId"));
    } else {
        char label[384];
        if (n == 2)
            snprintf(label, sizeof label, "%s, %s", text(first, "floor"), text(second, "floor"));
        else
            snprintf(label, sizeof label, "%d floors", n);
        // Sort a combined row by its first contributing floor, while keeping
        // the row distinct from an entry assigned to just that floor.
        setstr(line, "_firstLevel", text(first, "levelId"));
        setstr(line, "floor", label);
    }
}
static Json *build_list(Json *p, Json *source, bool sum) {
    if (is(source, "kind", "report"))
        return report_copy(p, source);
    Json *scope = get(source, "scope"), *levels = get(p, "levels");
    bool level = is(scope, "kind", "level"), room = is(scope, "kind", "room");
    bool selected = room || is(scope, "kind", "selection");
    const char *wanted = level ? text(scope, "levelId") : NULL;
    Json *tag = room ? find_id(get(p, "roomTags"), text(scope, "roomId")) : NULL;
    if ((room && !tag) || (level && !find_id(levels, wanted)))
        return report_copy(p, NULL);
    CostDetails detail = {.parts = sum ? NULL : node(OBJECT)};
    bool split_floors = !selected && count(levels) > 1;
    HouseFrame frame = {0};
    if (split_floors)
        frame = build_frame(p, FRAME_EVERY, false, NULL);
    Json *all = calculate(p, room ? text(tag, "levelId") : NULL, selected ? scope : NULL, sum ? NULL : &detail,
                          split_floors ? &frame : NULL, false);
    Json *rows = get(all, "rows"), *shares = split_floors ? floor_orders(p, all, &frame) : NULL;
    if (split_floors)
        free_frame(&frame);
    if (detail.limited)
        setbool(all, "limited", true);
    Json *split = sum ? NULL : node(ARRAY);
    Json *base = site_floor(p);
    for (int j = 0; j < count(rows);) {
        Json *line = at(rows, j), *g = get(shares, line->key), *parts = get(detail.parts, line->key);
        bool manual = get(line, "manualIndex") != NULL;
        if (split_floors && !manual && !g) {
            g = ensure(shares, line->key, ARRAY);
            Json *x = push(g, node(OBJECT));
            setstr(x, "levelId", id(base));
            setstr(x, "floor", text(base, "name"));
            setnum(x, "qty", num(line, "qty"));
        }
        if (g)
            allocate_order(g, line);
        if (level) {
            Json *part = NULL;
            EACH (g, k)
                if (is(at(g, k), "levelId", wanted)) {
                    part = at(g, k);
                    break;
                }
            if ((manual && !is(line, "levelId", wanted)) ||
                (g && (!part || (num(part, "qty") <= 1e-8 && num(part, "extra") <= 1e-8)))) {
                remove_at(rows, j);
                continue;
            }
            if (part)
                apply_order(p, line, part);
            g = NULL;
            for (int k = count(parts) - 1; k >= 0; k--)
                if (!is(at(parts, k), "levelId", wanted))
                    remove_at(parts, k);
        } else if (g)
            describe_floors(line, g);
        if (!sum) {
            if (count(parts) && !detail.limited) {
                g = parts;
                allocate_order(g, line);
            }
            int n = count(g);
            for (int k = 0; k < (n ? n : 1); k++) {
                Json *part = at(g, k);
                if (part && num(part, "qty") <= 1e-8 && num(part, "extra") <= 1e-8)
                    continue;
                if (count(split) >= MAX_LINES) {
                    setbool(all, "limited", true);
                    break;
                }
                Json *r = push(split, copy(line));
                if (part)
                    apply_order(p, r, part);
            }
        }
        j++;
    }
    drop(detail.parts);
    drop(shares);
    if (split)
        put(all, "rows", split);
    if (level || !sum)
        list_summary(all, num(all, "taxRate"));
    return all;
}
/* Calculating a room list must not create a persistent tag or an undo
   step. Resolve automatic rooms by the saved point on a temporary view. */
Json *materials_list(Json *p, Json *source, bool sum) {
    Json *scope = get(source, "scope"), *refs = get(scope, "refs");
    bool single = is(scope, "kind", "room");
    bool resolve = single && get(scope, "at");
    EACH (refs, k)
        if (is(at(refs, k), "type", "room") && get(at(refs, k), "at"))
            resolve = true;
    Json *tags = get(p, "roomTags");
    if (!resolve || !tags || is(source, "kind", "report"))
        return build_list(p, source, sum);
    Json *local = node(OBJECT), *spec = put(local, "scope", copy(scope));
    Json view = *p;
    view.cap = view.n;
    view.child = resize(NULL, (size_t)view.n * sizeof *view.child);
    Json *temp = copy(tags);
    EACH (p, i)
        view.child[i] = at(p, i) == tags ? temp : at(p, i);
    Json *levels = get(p, "levels"), *selected = get(spec, "refs");
    EACH (levels, k) {
        Json *level = at(levels, k);
        Faces f = {0};
        bool scanned = false;
        for (int j = 0; j < (single ? 1 : count(selected)); j++) {
            Json *ref = single ? spec : at(selected, j);
            const char *key = single ? "roomId" : "id";
            if ((!single && !is(ref, "type", "room")) || !is(ref, "levelId", id(level)) || !get(ref, "at") ||
                !*text(ref, key) || find_id(temp, text(ref, key)))
                continue;
            if (!scanned) {
                f = detect(&view, id(level));
                scanned = true;
            }
            int index = room_at(&f, pt(ref, "at"));
            if (index < 0)
                continue;
            Room *r = f.room + index;
            if (r->tag)
                setstr(ref, key, id(r->tag));
            else {
                r->tag = push(temp, node(OBJECT));
                setstr(r->tag, "id", text(ref, key));
                setstr(r->tag, "levelId", id(level));
                setpt(r->tag, "at", r->label);
            }
        }
        free_faces(&f);
    }
    Json *list = build_list(&view, local, sum);
    drop(temp);
    free(view.child);
    drop(local);
    return list;
}
bool estimate_csv(FILE *f) {
    Json *report = estimate(plan(), NULL), *rows = get(report, "rows");
    if (flag(report, "limited")) {
        drop(report);
        return false;
    }
    fputs("\xef\xbb\xbf"
          "Category,Code,Item,Supplier,Unit,Count,Extra,Price,Markup %,Labor,Equipment,Material total,Markup "
          "total,Labor total,Equipment total,Line total,Status\r\n",
          f);
    const char *columns[] = {"category",     "code",        "description",     "supplier",
                             "unit",         "qty",         "extra",           "unitCost",
                             "markup",       "labor",       "equipment",       "material",
                             "markupAmount", "laborAmount", "equipmentAmount", "subtotal"};
    EACH (rows, i) {
        Json *r = at(rows, i);
        for (int j = 0; j < COUNT(columns); j++) {
            if (j)
                fputc(',', f);
            if (j < 5)
                csv_cell(f, text(r, columns[j]));
            else
                fprintf(f, j < 7 ? "%.6f" : "%.2f", num(r, columns[j]));
        }
        fprintf(f, ",%s\r\n", flag(r, "missing") ? "Missing price" : "");
    }
    fprintf(f,
            "Subtotal,,,,,,,,,,,,,,,%.2f\r\nTax on materials,,,,,,,,,,,,,,,%.2f\r\nTotal "
            "(USD),,,,,,,,,,,,,,,%.2f\r\n",
            num(report, "subtotal"), num(report, "tax"), num(report, "total"));
    drop(report);
    return !ferror(f);
}
