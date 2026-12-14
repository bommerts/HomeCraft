#include "desktop.h"

bool opening_rooms(const Faces *f, Json *w, Json *o, int sides[2]) {
    bool exterior = false;
    opening_side(app.lib, plan(), f, w, o, sides, &exterior);
    return *text(o, "location") ? is(o, "location", "exterior") : exterior;
}
static Json *priced(Json *rows, const char *category, const char *code, const char *item, const char *unit,
                    double n, double price) {
    Json *r = quantity(rows, category, code, item, unit, n);
    if (r)
        setnum(r, "unitCost", price);
    return r;
}
static double casing_length(Json *o, Json *r, double trim, bool bottom) {
    double width = num(o, "width") + trim * 2, h = num(o, "height"), rise = num(r, "rise"),
           base = bottom ? width : 0;
    if (rise <= 0 || width <= 0)
        return base + 2 * (h + trim) + width;
    double half = width * .5, z = rise + trim, total = 0;
    bool circular = is(r, "arch", "round") || is(r, "arch", "segment"),
         gothic = is(r, "arch", "gothic") && z > half;
    V last = v(0, 0);
    for (int i = 0; i <= 16; i++) {
        double t = i / 16.;
        V a;
        if (circular) {
            double radius = (half * half + z * z) / (2 * z), cy = z - radius;
            double angle = PI / 2 + (1 - t) * atan2(half, -cy);
            a = v(radius * cos(angle), cy + radius * sin(angle));
        } else if (gothic) {
            double cx = (z * z - half * half) / width, angle = PI + (atan2(z, -cx) - PI) * t;
            a = v(cx + (cx + half) * cos(angle), (cx + half) * sin(angle));
        } else if (is(r, "arch", "tudor") || is(r, "arch", "gothic"))
            a = v(-half * (1 - t * t), z * t);
        else
            a = v(-half * cos(PI * t * .5), z * sin(PI * t * .5));
        if (i)
            total += dist(a, last);
        last = a;
    }
    return base + 2 * (h - rise + total);
}
static void opening_part(Json *rows, Json *w, Json *o, const Faces *f) {
    int sides[2];
    bool ext = opening_rooms(f, w, o, sides), privacy = false;
    for (int i = 0; i < 2; i++)
        if (sides[i] >= 0) {
            Json *tag = f->room[sides[i]].tag;
            privacy |= is(tag, "type", "bath") || is(tag, "type", "bedroom");
        }
    Json *spec = definition(app.lib, o), *r = opening_details(o), *def = get(spec, "defaults");
    const char *family = text(r, "family"), *arch = num(r, "rise") > 0 ? text(r, "arch") : "";
    bool win = is(o, "kind", "window") && !SAME(family, "niche"), door = is(o, "kind", "door"),
         pair = flag(r, "pair");
    bool jamb = SAME(family, "cased") || SAME(family, "wrapped") || SAME(family, "pass-through");
    double width = num(o, "width"), height = num(o, "height");
    double factor = clamp(width * height / fmax(1, num(def, "width") * num(def, "height")), .6, 2.5);
    double cost =
        num(spec, "cost") * (jamb ? 1 : (.55 + .45 * factor) * (pair && SAME(family, "hinged") ? 1.9 : 1));
    char code[256], item[384], legacy[256];
    if (jamb)
        snprintf(code, sizeof code, "dwl-jamb-%s-%.0fx%.0f", family, round(width), round(height));
    else
        snprintf(code, sizeof code, "dwl-%s-%.0fx%.0f%s%s", id(spec), round(width), round(height),
                 *arch ? "-" : "", arch);
    snprintf(item, sizeof item, "%s%s %.4g x %.4g in", text(spec, "label"), jamb ? " jamb set" : "", width,
             height);
    Json *line = priced(rows,
                        win    ? "Windows"
                        : door ? "Doors"
                               : "Interior Trim",
                        code, item, "ea", 1, round(cost));
    snprintf(legacy, sizeof legacy, "%s/%s/%.4gx%.4g",
             win   ? "window"
             : ext ? "door-exterior"
                   : "door-interior",
             *text(o, "style") ? text(o, "style") : "standard", width, height);
    cost_ref(line, o);
    if (line)
        setstr(line, "legacyCode", legacy);
    if (SAME(family, "double") || SAME(family, "hinged") || SAME(family, "entry")) {
        if (ext)
            priced(rows, "Doors", "dwl-hw-entry", "Entry handleset with deadbolt", "ea", 1, 185);
        else if (privacy)
            priced(rows, "Doors", "dwl-hw-privacy", "Privacy lever set", "ea", 1, 38);
        else
            priced(rows, "Doors", "dwl-hw-passage", "Passage lever set", "ea", 1, 32);
        if (pair)
            priced(rows, "Doors", "dwl-hw-dummy", "Dummy lever and flush bolts", "ea", 1, 45);
        priced(rows, "Doors", "dwl-hw-hinge", "3-1/2 in butt hinge", "ea", pair ? 6 : 3, 6);
    } else {
        static const struct {
            const char *family, *suffix, *name;
            int cost;
        } kits[] = {{"pocket", "pocket", "Pocket door frame kit and pulls", 120},
                    {"bifold", "bifold", "Bifold track and pivot hardware", 28},
                    {"barn", "barn", "Barn door track kit", 165},
                    {"bypass", "bypass", "Bypass track and pulls", 45},
                    {"sliding", "patio", "Patio door handle set", 60},
                    {"garage", "opener", "Garage door opener", 320},
                    {"shower", "shower", "Shower door hinges and pull", 95}};
        for (int i = 0; i < COUNT(kits); i++)
            if (SAME(family, kits[i].family)) {
                snprintf(code, sizeof code, "dwl-hw-%s", kits[i].suffix);
                int count0 = (SAME(family, "pocket") && pair) || num(r, "bifoldPanels") == 4 ? 2 : 1;
                priced(rows, "Doors", code, kits[i].name, "ea", count0, kits[i].cost);
            }
    }
    Json *cs = get(r, "casing");
    bool auto0 = is(r, "sillTrim", "auto"),
         stool = win && (auto0 || is(r, "sillTrim", "stool-apron") || is(r, "sillTrim", "both"));
    bool outside = ext && (auto0 || is(r, "sillTrim", "exterior") || is(r, "sillTrim", "both"));
    double inner = 0;
    for (int i = 0; i < 2; i++) {
        const char *style = text(cs, i ? "extStyle" : "style");
        if (!option(cs, i ? "exterior" : "interior", true) || SAME(style, "none") ||
            (i ? !ext : SAME(family, "shower")))
            continue;
        double size = number(cs, i ? "extWidth" : "width", SAME(style, "brickmould") ? 2 : 3.5);
        if (!i)
            inner = size;
        double lf = casing_length(o, r, size, win && !stool) * (i || ext ? 1 : 2) / 12;
        snprintf(code, sizeof code, "dwl-casing-%s-%s-%.6g", i ? "ext" : "int", style, size);
        snprintf(item, sizeof item, "%s casing, %s %.6g in", i ? "Exterior" : "Interior", style, size);
        priced(rows, i ? "Exterior Trim" : "Interior Trim", code, item, "lf", round(lf * 10) / 10,
               i                          ? (SAME(style, "brickmould") ? 2.4 : 3.1)
               : SAME(style, "craftsman") ? 4.2
               : SAME(style, "colonial")  ? 2.6
                                          : 2.1);
    }
    if (stool) {
        priced(rows, "Interior Trim", "dwl-stool", "Window stool", "lf",
               round((width + 2 * inner + 1.5) / 1.2) / 10, 4.5);
        priced(rows, "Interior Trim", "dwl-apron", "Window apron", "lf", round((width + 2 * inner) / 1.2) / 10,
               2.2);
    }
    if (win && outside)
        priced(rows, "Exterior Trim", "dwl-ext-sill", "Exterior window sill", "lf",
               round((width + 2 * num(cs, "extWidth") + 2) / 1.2) / 10, 6.5);
    if (door && outside && !SAME(family, "garage")) {
        snprintf(code, sizeof code, "dwl-threshold-%.0f", round(width));
        priced(rows, "Exterior Trim", code, "Threshold", "ea", 1, 38);
    }
    if (SAME(family, "pass-through"))
        priced(rows, "Interior Trim", "dwl-shelf", "Pass-through shelf", "lf",
               round((width + 2 * num(cs, "width") + 3) / 1.2) / 10, 9);
    if (SAME(family, "bay") || SAME(family, "box") || SAME(family, "bow"))
        priced(rows, "Interior Trim", "dwl-seat", "Window seat board", "lf", round((width + 3) / 1.2) / 10, 14);
    drop(r);
}
void opening_costs(Json *rows, Json *w, Json *o, const Faces *f) {
    Json *parts = opening_parts(o);
    if (parts) {
        EACH (parts, i)
            opening_part(rows, w, at(parts, i), f);
        drop(parts);
    } else
        opening_part(rows, w, o, f);
}

typedef struct {
    V3 pos;
    Json *level;
    int group;
    bool placed;
} Outlet;
static V3 terminal(Json *l, Json *o) {
    V p = device_anchor(o);
    return (V3){p.x, p.y, num(l, "elevation") + num(o, "elevation") + num(o, "height") * .5};
}
static V3 panel_point(Json *p) {
    Json *a = get(p, "objects"), *l = site_floor(p);
    EACH (a, i) {
        Json *o = at(a, i);
        if (is(o, "catalogId", "el-panel"))
            return terminal(find_id(get(p, "levels"), text(o, "levelId")), o);
    }
    Json *walls = get(p, "walls");
    Bounds b = {0};
    EACH (walls, i)
        if (is(at(walls, i), "levelId", id(l))) {
            include(&b, pt(at(walls, i), "a"));
            include(&b, pt(at(walls, i), "b"));
        }
    return b.valid ? (V3){b.lo.x, b.lo.y, num(l, "elevation") + 48} : (V3){0};
}
static double cable_run(V3 a, V3 b) {
    return fabs(a.x - b.x) + fabs(a.y - b.y) + fabs(a.z - b.z) + 24;
}
static double cable_chain(V3 panel, Outlet *points, int n) {
    double sum = 0;
    for (int i = 0; i < n; i++) {
        if (points[i].placed)
            continue;
        V3 last = panel;
        for (bool first = true;; first = false) {
            int next = -1;
            double min = INFINITY;
            for (int j = i; j < n; j++) {
                if (points[j].placed || points[j].level != points[i].level ||
                    points[j].group != points[i].group)
                    continue;
                double d = hypot(points[j].pos.x - last.x, points[j].pos.y - last.y);
                if (d < min) {
                    min = d;
                    next = j;
                }
            }
            if (next < 0)
                break;
            points[next].placed = true;
            if (!first)
                sum += cable_run(last, points[next].pos);
            last = points[next].pos;
        }
    }
    return sum * 1.2;
}

void electrical_costs(Json *p, const char *level, Json *report) {
    Json *rows = get(report, "rows"), *objects = get(p, "objects"), *levels = get(p, "levels");
    if (!count(objects))
        return;
    Scene scene = {.plan = p, .lib = app.lib};
    chimney_list(&scene);
    double pipe = 0, brick = 0;
    for (int i = 0; i < scene.nstacks; i++) {
        Chimney c = scene.stacks[i];
        if (level && !is(c.owner, "levelId", level))
            continue;
        if (c.pipe)
            pipe += (c.top - c.base) / 12;
        else
            brick += (c.top - c.base) / 12;
    }
    free(scene.stacks);
    priced(rows, "Fireplaces", "chimney-masonry", "Masonry chimney with crown and flue liner", "lf",
           round(brick * 10) / 10, 260);
    priced(rows, "Fireplaces", "chimney-pipe", "Stovepipe / class-A chimney", "lf", round(pipe * 10) / 10, 85);
    Json *labels = switch_labels(p, level);
    enum { LIGHT, GENERAL, COUNTER, RANGE, DRYER, NONE_GROUP };
    int group[NONE_GROUP] = {0}, boxes[4] = {0}, additional = 0, n = 0;
    V3 center[3] = {0}, panel = panel_point(p);
    double cable[4] = {0};
    Outlet *points = resize(NULL, sizeof(*points) * (size_t)fmin(4096, count(objects)));
    const char *cat = "Electrical";
    EACH (objects, i) {
        Json *o = at(objects, i);
        if ((level && !is(o, "levelId", level)) || !device_connectable(o))
            continue;
        Json *l = find_id(levels, text(o, "levelId")), *m = device_meta(o);
        if (!m) {
            additional++;
            if (is(definition(app.lib, o), "mount", "ceiling"))
                boxes[1]++;
            continue;
        }
        V3 pos = terminal(l, o);
        char code[192];
        snprintf(code, sizeof code, "elec-%s", id(m));
        const char *name = text(m, "description");
        double cost = num(m, "cost");
        if (is(m, "kind", "switch") && !*text(m, "mod") && !is(m, "id", "el-switch-wp")) {
            const char *type = text(labels, id(o));
            bool three = SAME(type, "S3"), four = SAME(type, "S4");
            snprintf(code, sizeof code, "elec-switch-s%s", three ? "3" : four ? "4" : "");
            name = three ? "3-way switch, 15 A" : four ? "4-way switch, 15 A" : "Single-pole switch, 15 A";
            cost = three ? 6 : four ? 14 : 3;
        }
        cost_ref(priced(rows, cat, code, name, "ea", 1, cost), o);
        boxes[0] += is(m, "box", "wall");
        boxes[1] += is(m, "box", "ceiling");
        boxes[2] += is(m, "box", "fan");
        boxes[3] += flag(m, "plate");
        int g = NONE_GROUP;
        if (is(m, "kind", "light") || is(m, "kind", "fan"))
            g = LIGHT;
        else if (is(m, "circuit", "range"))
            g = RANGE;
        else if (is(m, "circuit", "dryer"))
            g = DRYER;
        else if (is(m, "kind", "outlet") && !*text(m, "circuit"))
            g = is(m, "id", "el-outlet-gfci") && pos.z - num(l, "elevation") >= 36 ? COUNTER : GENERAL;
        if (g == NONE_GROUP)
            continue;
        group[g]++;
        if (g == RANGE || g == DRYER)
            cable[g == RANGE ? 2 : 3] += cable_run(panel, pos) * 1.1;
        else {
            center[g] = plus(center[g], pos);
            if (g != LIGHT) {
                if (n < 4096)
                    points[n++] = (Outlet){pos, l, g};
                else
                    setbool(report, "limited", true);
            }
        }
    }
    drop(labels);
    int breakers[] = {(group[LIGHT] + additional + 11) / 12, (group[GENERAL] + 7) / 8,
                      group[COUNTER] ? (int)fmax(2, (group[COUNTER] + 5) / 6) : 0, group[RANGE], group[DRYER]};
    for (int i = 0; i < 3; i++)
        if (group[i])
            cable[i == LIGHT ? 0 : 1] += breakers[i] * cable_run(panel, times(center[i], 1. / group[i]));
    cable[1] += cable_chain(panel, points, n);
    free(points);
    Json *wires = get(p, "wires");
    if (count(wires))
        EACH (levels, k) {
            Json *l = at(levels, k);
            if (level && !SAME(level, id(l)))
                continue;
            Faces rooms = {0};
            bool detected = false;
            EACH (wires, j) {
                Json *wire = at(wires, j);
                if (!is(wire, "levelId", id(l)))
                    continue;
                Json *pair[] = {find_id(objects, text(wire, "from")), find_id(objects, text(wire, "to"))};
                if (!pair[0] || !pair[1])
                    continue;
                if (!detected) {
                    rooms = detect(p, id(l));
                    detected = true;
                }
                double length0 = wire_length(p, wire);
                for (int side = 0; side < 2; side++) {
                    Json *o = pair[side];
                    int room = room_at(&rooms, xy(o));
                    double h = room >= 0 ? ceiling_base(&rooms, room, num(l, "height")) : num(l, "height");
                    length0 += fmax(0, h - num(o, "elevation") - num(o, "height") * .5);
                }
                cable[0] += length0 * 1.2;
            }
            free_faces(&rooms);
        }
    static const struct {
        const char *code, *label;
        double cost;
    } stock[] = {{"elec-box-1g", "Device box, 1-gang (new work)", 1.2},
                 {"elec-box-ceiling", "Ceiling box, round", 3},
                 {"elec-box-fan", "Fan-rated ceiling box", 12},
                 {"elec-plate-1g", "Cover plate, 1-gang", 1.5},
                 {"elec-nm-14-2", "NM-B cable 14/2 with ground (lighting)", .65},
                 {"elec-nm-12-2", "NM-B cable 12/2 with ground (receptacles)", .95},
                 {"elec-nm-6-3", "NM-B cable 6/3 with ground (range)", 4.6},
                 {"elec-nm-10-3", "NM-B cable 10/3 with ground (dryer)", 1.9},
                 {"elec-brk-15", "Breaker 15 A single-pole AFCI (lighting)", 45},
                 {"elec-brk-20", "Breaker 20 A single-pole AFCI/GFCI (receptacles)", 48},
                 {"elec-brk-50-2p", "Breaker 50 A 2-pole (range)", 22},
                 {"elec-brk-30-2p", "Breaker 30 A 2-pole (dryer)", 18}};
    int circuits[] = {breakers[LIGHT], breakers[GENERAL] + breakers[COUNTER], breakers[RANGE], breakers[DRYER]};
    for (int i = 0; i < COUNT(stock); i++) {
        bool wire = i >= 4 && i < 8;
        double q = wire ? ceil(cable[i % 4] / 12) : i < 4 ? boxes[i] : circuits[i % 4];
        Json *r = priced(rows, cat, stock[i].code, stock[i].label, wire ? "lf" : "ea", q, stock[i].cost);
        if (wire && r)
            setstr(r, "notes", "Drawn connections x 1.2 plus home runs to the panel");
    }
}
