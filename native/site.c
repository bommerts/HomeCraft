#include "desktop.h"

// One immutable surface per open plan. Render jobs can keep the previous
// surface alive while the main thread moves on to a new edit.
struct TerrainCache {
    TerrainField *field;
    Json *perimeter;
    uint64_t stamp;
    double last_z;
    bool frozen, has_z;
};
void terrain_forget(Document *d) {
    if (!d->terrain_cache)
        return;
    terrain_free(d->terrain_cache->field);
    drop(d->terrain_cache->perimeter);
    free(d->terrain_cache);
    d->terrain_cache = NULL;
}
void terrain_reset(Document *d) {
    terrain_forget(d);
    d->terrain_cache = resize(NULL, sizeof *d->terrain_cache);
    *d->terrain_cache = (struct TerrainCache){0};
    if (!option(get(d->plan, "terrain"), "autoRebuild", true))
        terrain_rebuild(d);
}
static uint64_t surface_stamp(Json *p) {
    Json *t = get(p, "terrain");
    const char *keys[] = {"perimeter", "points",   "lines",     "modifiers", "breaks",
                          "smoothing", "pad",      "padMargin", "datum",     "elevationMode",
                          "surfaceAt", "refPoint", "quality",   "triangles", "clipBuilding"};
    uint64_t stamp = json_stamp(0, get(settings(p), "grade"));
    stamp = json_stamp(stamp, property(p, "foundation.grade"));
    for (int i = 0; i < COUNT(keys); i++)
        stamp = json_stamp(stamp, get(t, keys[i]));
    const char *sets[] = {"walls", "wallTypes", "propertyLines", "paved", "terrainWalls", "fences"};
    stamp = json_stamp(stamp, get(site_floor(p), "id"));
    for (int i = 0; i < COUNT(sets); i++)
        stamp = json_stamp(stamp, get(p, sets[i]));
    return stamp;
}
static void clear_field(struct TerrainCache *cache) {
    if (!cache)
        return;
    terrain_free(cache->field);
    cache->field = NULL;
    cache->frozen = false;
}
static TerrainField *cached_field(Document *d) {
    Json *p = d->plan, *t = get(p, "terrain");
    struct TerrainCache *cache = d->terrain_cache;
    if (!cache || !t || flag(t, "cleared")) {
        clear_field(cache);
        return NULL;
    }
    bool freeze = !option(t, "autoRebuild", true);
    if (freeze && cache->frozen && cache->field)
        return cache->field;
    uint64_t stamp = surface_stamp(p);
    if (!cache->field || cache->stamp != stamp) {
        clear_field(cache);
        cache->field = terrain_compute(p);
        cache->stamp = stamp;
    }
    cache->frozen = freeze;
    return cache->field;
}
void terrain_rebuild(Document *d) {
    clear_field(d->terrain_cache);
    cached_field(d);
}
void terrain_commit(Document *d) {
    struct TerrainCache *cache = d->terrain_cache;
    if (!cache)
        return;
    Json *t = get(d->plan, "terrain");
    if (!t || flag(t, "cleared"))
        clear_field(cache);
    else if (!option(t, "autoRebuild", true))
        cached_field(d);
    else
        cache->frozen = false;
}
bool terrain_outdated(Document *d) {
    struct TerrainCache *c = d->terrain_cache;
    Json *t = get(d->plan, "terrain");
    return t && !flag(t, "cleared") && !option(t, "autoRebuild", true) && c && c->field && c->frozen &&
           c->stamp != surface_stamp(d->plan);
}
// Editing an automatic boundary fixes it in place. Reading its handles must
// leave it automatic so later additions can still expand the site.
Json *site_perimeter(Json *t) {
    Json *pts = get(t, "perimeter");
    struct TerrainCache *c = app.doc.terrain_cache;
    if (!c || !t || t != get(plan(), "terrain") || count(pts) >= 3)
        return pts;
    Bounds b = site_perimeter_bounds(plan());
    if (!b.valid)
        return NULL;
    V q[] = {b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)};
    if (!c->perimeter)
        c->perimeter = node(ARRAY);
    for (int i = 0; i < COUNT(q); i++)
        if (i < count(c->perimeter))
            setxy(at(c->perimeter, i), q[i]);
        else
            push(c->perimeter, point(q[i]));
    return c->perimeter;
}
TerrainField *terrain_field(Json *p) {
    if (p != app.doc.plan || !app.doc.terrain_cache)
        return terrain_compute(p);
    TerrainField *f = cached_field(&app.doc);
    if (f)
        f->refs++;
    return f;
}
double site_default_elevation(V q) {
    struct TerrainCache *cache = app.doc.terrain_cache;
    if (cache && cache->has_z)
        return cache->last_z;
    TerrainField *f = terrain_field(plan());
    double z = terrain_value(f, q);
    terrain_free(f);
    return units(plan()) >= MM ? round(z * 2.54) / 2.54 : round(z);
}
void site_last_elevation(double z) {
    struct TerrainCache *cache = app.doc.terrain_cache;
    if (cache) {
        cache->last_z = z;
        cache->has_z = true;
    }
}

Json *site_prefs(Json *p) {
    Json *def = copy(property(app.lib.data, "site.defaults"));
    if (!def)
        def = node(OBJECT);
    merge_fields(def, get(settings(p), "site"));
    return def;
}
static Json *initial_terrain(Json *p) {
    Json *cfg = site_prefs(p), *t = copy(property(app.lib.data, "site.terrain"));
    if (!t)
        t = node(OBJECT);
    setstr(t, "id", "terrain");
    setbool(t, "pad", option(cfg, "pad", true));
    setnum(t, "padMargin", number(cfg, "padMargin", 60));
    setstr(t, "material", text(cfg, "terrainMaterial"));
    setstr(t, "skirtMaterial", text(cfg, "skirtMaterial"));
    setnum(t, "skirt", number(cfg, "skirt", 24));
    setbool(t, "showContours", true);
    put(t, "contourInterval", node(NIL));
    put(t, "primaryEvery", node(NIL));
    drop(cfg);
    return t;
}
Json *terrain_edit(void) {
    Json *t = get(plan(), "terrain");
    if (!t || t->kind != OBJECT)
        t = put(plan(), "terrain", initial_terrain(plan()));
    const char *groups[] = {"perimeter", "points", "lines", "modifiers", "breaks"};
    for (int i = 0; i < COUNT(groups); i++)
        ensure(t, groups[i], ARRAY);
    setbool(t, "cleared", false);
    return t;
}
static void bound_value(Json *o, const char *key, double def, double lo, double hi) {
    double x = number(o, key, NAN);
    if (!isfinite(x) || x < lo || x > hi)
        setnum(o, key, clamp(isfinite(x) ? x : def, lo, hi));
}
static bool site_coord(Json *q) {
    if (!q || q->kind != OBJECT)
        return false;
    bound_value(q, "x", 0, -1e7, 1e7);
    bound_value(q, "y", 0, -1e7, 1e7);
    return true;
}
// Consecutive clicks closer than half an inch do not form a segment.
// Compact in place, keeping surviving points and their references stable.
static int clean_route(Json *a, bool closed) {
    if (!a || a->kind != ARRAY)
        return 0;
    int n = 0;
    EACH (a, i) {
        Json *q = at(a, i);
        if (site_coord(q) && (!n || dist(xy(q), xy(at(a, n - 1))) > .5))
            a->child[n++] = q;
        else
            drop(q);
    }
    if (closed && n > 2 && dist(xy(at(a, 0)), xy(at(a, n - 1))) <= .5)
        drop(at(a, --n));
    a->n = n;
    return n;
}
static void bound_gates(Json *f) {
    Json *gates = get(f, "gates");
    if (!gates)
        return;
    if (gates->kind != ARRAY) {
        unset(f, "gates");
        return;
    }
    double total = site_path_length(get(f, "pts"), flag(f, "closed"));
    for (int i = count(gates) - 1; i >= 0; i--) {
        Json *g = at(gates, i);
        if (g->kind != OBJECT || total < 12) {
            remove_at(gates, i);
            continue;
        }
        // Keep an intentional full-width opening. Reserve end clearance only
        // when a resize has made the gate longer than the entire route.
        bound_value(g, "width", 42, 12, num(g, "width") > total ? fmax(12, total - 12) : total);
        double r = num(g, "width") / 2;
        bound_value(g, "s", 0, r, total - r);
    }
    if (!count(gates))
        unset(f, "gates");
}
static bool clean_site_item(Json *o, const char *group, bool loading) {
    if (o->kind != OBJECT)
        return false;
    if (!*id(o))
        assign_entity_id(o, group);
    if (SAME(group, "points")) {
        if (!site_coord(get(o, "p")))
            return false;
        bound_value(o, "z", 0, -1e7, 1e7);
        return true;
    }
    bool closed = flag(o, "closed");
    if (SAME(group, "modifiers")) {
        if (!is(o, "kind", "hill") && !is(o, "kind", "valley") && !is(o, "kind", "flat") &&
            !is(o, "kind", "raised") && !is(o, "kind", "lowered") && !is(o, "kind", "hole"))
            return false;
        bound_value(o, "height", 48, -1e6, 1e6);
        if (site_coord(get(o, "c"))) {
            bound_value(o, "r", 60, 0, 1e6);
            return num(o, "r") >= 6;
        }
        unset(o, "c");
        closed = true;
    } else if (SAME(group, "lines")) {
        bound_value(o, "z", 0, -1e7, 1e7);
    } else if (SAME(group, "paved")) {
        if (is(o, "shape", "polygon"))
            setstr(o, "shape", "area");
        closed = is(o, "shape", "area");
        if (!closed && !is(o, "shape", "line"))
            setstr(o, "shape", "line");
        if (loading && !get(property(app.lib.data, "site.paved"), text(o, "kind")))
            setstr(o, "kind", "path");
        if (!*text(o, "material"))
            setstr(o, "material", "concrete");
        bound_value(o, "width", 48, 1, 1e5);
        bound_value(o, "thickness", 4, .01, 240);
        if (get(o, "raise"))
            bound_value(o, "raise", 1, -1e4, 1e4);
        else if (loading)
            setnum(o, "raise", number(get(property(app.lib.data, "site.paved"), text(o, "kind")), "raise", 1));
    } else if (SAME(group, "terrainWalls")) {
        if (loading && !get(property(app.lib.data, "site.walls"), text(o, "kind")))
            setstr(o, "kind", "wall");
        if (!*text(o, "material"))
            setstr(o, "material", "concrete");
        bound_value(o, "height", 24, 0, 2400);
        bound_value(o, "thickness", 8, .01, 240);
        closed = false;
    } else if (SAME(group, "fences")) {
        if (loading && !get(property(app.lib.data, "site.styles"), text(o, "style")))
            setstr(o, "style", "privacy");
        bound_value(o, "height", 72, 1, 600);
        bound_value(o, "postSpacing", 96, 12, 1200);
    } else if (SAME(group, "breaks"))
        closed = false;
    int n = clean_route(get(o, "pts"), closed);
    if (n < (closed ? 3 : 2))
        return false;
    if (SAME(group, "fences"))
        bound_gates(o);
    return true;
}
void site_normalize(Json *p, bool loading) {
    Json *t = get(p, "terrain");
    if (t && t->kind != OBJECT) {
        unset(p, "terrain");
        t = NULL;
    }
    if (t) {
        if (!*id(t))
            setstr(t, "id", "terrain");
        Json *per = get(t, "perimeter");
        if (!per || per->kind != ARRAY || (count(per) && clean_route(per, true) < 3))
            put(t, "perimeter", node(ARRAY));
        if (loading) {
            bool legacy = num(t, "contourInterval") == 12 && number(t, "primaryEvery", 5) == 5 &&
                          !flag(t, "customContours");
            if (legacy) {
                put(t, "contourInterval", node(NIL));
                put(t, "primaryEvery", node(NIL));
            }
            if (!is(t, "elevationMode", "auto") && !is(t, "elevationMode", "reference") &&
                !is(t, "elevationMode", "contour0") && !is(t, "elevationMode", "pad"))
                setstr(t, "elevationMode", isfinite(number(t, "datum", NAN)) ? "pad" : "auto");
            Json *base = initial_terrain(p);
            EACH (base, i) {
                Json *item = at(base, i);
                if (!get(t, item->key))
                    put(t, item->key, copy(item));
            }
            drop(base);
        }
        if (get(t, "refPoint") && !site_coord(get(t, "refPoint")))
            unset(t, "refPoint");
        if (isfinite(number(t, "contourInterval", NAN)))
            bound_value(t, "contourInterval", 12, .1, 1e6);
        if (isfinite(number(t, "primaryEvery", NAN)))
            bound_value(t, "primaryEvery", 5, 1, 1000);
        if (get(t, "contourSmoothing"))
            bound_value(t, "contourSmoothing", 1, 0, 6);
        if (get(t, "triangles"))
            bound_value(t, "triangles", 32000, 200, 124000);
        if (get(t, "padMargin"))
            bound_value(t, "padMargin", 60, 0, 1e5);
        if (get(t, "skirt"))
            bound_value(t, "skirt", 24, 0, 1e6);
    }
    const char *groups[] = {"points",        "lines", "modifiers", "breaks",
                            "propertyLines", "paved", "fences",    "terrainWalls"};
    for (int k = 0; k < COUNT(groups); k++) {
        Json *parent = k < 4 ? t : p, *list = get(parent, groups[k]);
        if (!list)
            continue;
        if (list->kind != ARRAY) {
            put(parent, groups[k], node(ARRAY));
            continue;
        }
        int n = 0;
        EACH (list, i) {
            Json *o = at(list, i);
            if (clean_site_item(o, groups[k], loading))
                list->child[n++] = o;
            else
                drop(o);
        }
        list->n = n;
    }
}
bool site_is_open(Json *o) {
    const char *g = entity_group(plan(), o);
    if (SAME(g, "paved"))
        return is(o, "shape", "line");
    if (SAME(g, "terrainWalls") || SAME(g, "breaks"))
        return true;
    return !flag(o, "closed") && (SAME(g, "propertyLines") || SAME(g, "lines") || SAME(g, "fences"));
}
bool site_is_path(Json *o) {
    const char *g = entity_group(plan(), o);
    return SAME(g, "paved") || SAME(g, "fences") || SAME(g, "terrainWalls") || SAME(g, "propertyLines") ||
           SAME(g, "lines") || SAME(g, "modifiers") || SAME(g, "breaks") || SAME(g, "terrain");
}
Json *site_offset(Json *path, double width, bool closed) {
    Json *result = node(ARRAY);
    int n = count(path);
    if (n < 2)
        return result;
    EACH (path, i) {
        V p = xy(at(path, i)), a = xy(at(path, (i + n - 1) % n)), b = xy(at(path, (i + 1) % n));
        V n1 = perp(unit(sub(p, a))), n2 = perp(unit(sub(b, p)));
        if (!i && !closed)
            n1 = n2;
        if (i == n - 1 && !closed)
            n2 = n1;
        V normal = add(n1, n2);
        double denom = dot(normal, n2);
        if (denom < .125) {
            push(result, point(add(p, mul(n1, width))));
            push(result, point(add(p, mul(n2, width))));
        } else
            push(result, point(add(p, mul(normal, width / denom))));
    }
    return result;
}
Json *site_polygon(Json *o) {
    if (!is(o, "shape", "line"))
        return site_path(o, true);
    Json *line = site_path(o, false);
    double r = num(o, "width") * .5;
    Json *ring = site_offset(line, r, false), *other = site_offset(line, -r, false);
    for (int i = count(other) - 1; i >= 0; i--)
        push(ring, copy(at(other, i)));
    drop(line);
    drop(other);
    return ring;
}
static bool curved_shape(int cmd) {
    return cmd == SITE_ROUND || cmd == SITE_KIDNEY || cmd == SITE_BED_ROUND || cmd == SITE_BED_KIDNEY ||
           cmd == SITE_GRASS_ROUND || cmd == SITE_POND_ROUND || cmd == SITE_POND_KIDNEY ||
           cmd == SITE_STEP_ROUND;
}
bool site_shape_tool(int cmd) {
    return cmd == SITE_HILL || cmd == SITE_VALLEY || cmd == SITE_ELEVATION ||
           (cmd >= SITE_FLAT && cmd <= SITE_HOLE) || cmd == SITE_DRIVE_LINE || cmd == SITE_WALK_LINE ||
           cmd == SITE_POLYGON || (cmd >= SITE_ROUND && cmd <= SITE_STEP_ROUND);
}
bool site_spline(int cmd) {
    return curved_shape(cmd) || cmd == SITE_HILL || cmd == SITE_VALLEY || cmd == SITE_SPLINE ||
           cmd == SITE_WALK_CURVE || cmd == SITE_DRIVE_CURVE || cmd == SITE_WALL_CURVE ||
           cmd == SITE_RETAIN_CURVE || cmd == SITE_CURB_CURVE;
}
Json *site_shape(int cmd, V a, V b) {
    bool kidney = cmd == SITE_KIDNEY || cmd == SITE_BED_KIDNEY || cmd == SITE_POND_KIDNEY;
    bool metric = units(plan()) >= MM;
    double size = cmd == SITE_ELEVATION    ? (metric ? 600 / 25.4 : 96)
                  : cmd == SITE_DRIVE_LINE ? 144
                  : cmd == SITE_WALK_LINE  ? 48
                  : cmd == SITE_STEP       ? 24
                  : metric                 ? 4000 / 25.4
                                           : 120;
    V center = mul(add(a, b), .5), r = v(fabs(b.x - a.x) / 2, fabs(b.y - a.y) / 2);
    if (r.x < 3 || r.y < 3 || dist(a, b) * fmax(.002, tool_zoom()) < 6) {
        double area = metric ? (kidney ? 6 : 13.6) / .00064516 : (kidney ? 67 : 150) * 144;
        double h = curved_shape(cmd) ? sqrt(area / (kidney ? 2.6 : PI)) : size / 2;
        r = v(h, h);
        center = a;
    }
    if (!curved_shape(cmd)) {
        Json *box = node(ARRAY);
        push(box, point(sub(center, r)));
        push(box, point(add(center, v(r.x, -r.y))));
        push(box, point(add(center, r)));
        push(box, point(add(center, v(-r.x, r.y))));
        return box;
    }
    const V curve[] = {{-1, -1},   {.1, -1},   {1, -.85},  {1, .35}, {.55, 1},
                       {-.15, .9}, {-.2, .15}, {-.75, .1}, {-1, -.3}};
    Json *ring = node(ARRAY);
    for (int i = 0; i < (kidney ? COUNT(curve) : 8); i++) {
        V dir = kidney ? curve[i] : rotate(v(1, 0), PI * i / 4);
        V q = add(center, v(dir.x * r.x * 1.1, dir.y * r.y * 1.1));
        push(ring, point(v(floor(q.x * 100 + .5) / 100, floor(q.y * 100 + .5) / 100)));
    }
    return ring;
}

const char *site_surface(Json *p, Json *o) {
    const char *paint = surface_override(p, o, "surface");
    return *paint ? paint : *text(o, "material") ? text(o, "material") : "concrete";
}
double site_run_length(Json *o) {
    if (!flag(o, "spline"))
        return site_path_length(get(o, "pts"), false);
    Json *line = site_path(o, false);
    double result = site_path_length(line, false);
    drop(line);
    return result;
}
static Json *join_section(Json *p, Json *o) {
    Json *list = get(p, "paved"), *pts = get(o, "pts");
    if (!is(o, "shape", "line") || flag(o, "spline") || count(pts) < 2)
        return o;
    EACH (list, i) {
        Json *other = at(list, i), *q = get(other, "pts");
        if (other == o || !is(other, "shape", "line") || !is(other, "kind", text(o, "kind")) ||
            flag(other, "spline") || !SAME(site_surface(p, other), site_surface(p, o)) ||
            fabs(num(o, "width") - num(other, "width")) > .5 || flag(other, "curb") != flag(o, "curb") ||
            count(q) < 2 || count(q) + count(pts) > 4096)
            continue;
        for (int a = 0; a < 2; a++)
            for (int b = 0; b < 2; b++) {
                V end = xy(at(q, a ? 0 : count(q) - 1)), start = xy(at(pts, b ? count(pts) - 1 : 0));
                if (dist(end, start) >= 1)
                    continue;
                Json *joined = node(ARRAY);
                if (!a)
                    EACH (q, j)
                        push(joined, copy(at(q, j)));
                for (int j = 1; j < count(pts); j++) {
                    int k = a ? count(pts) - j : j;
                    push(joined, copy(at(pts, b ? count(pts) - k - 1 : k)));
                }
                if (a)
                    EACH (q, j)
                        push(joined, copy(at(q, j)));
                put(other, "pts", joined);
                remove_at(list, count(list) - 1);
                return other;
            }
    }
    return o;
}
static const char *paved_kind(int cmd) {
    if (cmd == DRIVE || cmd == SITE_DRIVE_CURVE || cmd == SITE_DRIVE_LINE)
        return "driveway";
    if (cmd == SIDEWALK || cmd == SITE_WALK_CURVE || cmd == SITE_WALK_LINE)
        return "sidewalk";
    if (cmd == SITE_PATH)
        return "path";
    if (cmd >= SITE_BED && cmd <= SITE_BED_KIDNEY)
        return "garden-bed";
    if (cmd == SITE_GRASS || cmd == SITE_GRASS_ROUND)
        return "grass";
    if (cmd >= SITE_POND && cmd <= SITE_POND_KIDNEY)
        return "pond";
    if (cmd == SITE_STEP || cmd == SITE_STEP_ROUND)
        return "stepping";
    return "patio";
}
static bool path_tool(int cmd) {
    return cmd == DRIVE || cmd == SIDEWALK || cmd == SITE_DRIVE_CURVE || cmd == SITE_WALK_CURVE ||
           cmd == SITE_PATH;
}

bool site_placement(int cmd) {
    return cmd == DRIVE || cmd == SIDEWALK || cmd == SITE_POLYGON ||
           (cmd >= SITE_DRIVE_CURVE && cmd <= SITE_FENCE);
}
static char *paving_override(const char *kind) {
    const char *names[] = {"path", "patio", "garden-bed", "pond", "grass", "stepping"};
    for (int i = 0; i < COUNT(names); i++)
        if (SAME(kind, names[i]))
            return app.site_preset.material[i];
    return NULL;
}
static const char *new_paving_material(Json *cfg, const char *kind) {
    char *custom = paving_override(kind);
    if (custom && *custom)
        return custom;
    if (SAME(kind, "driveway"))
        return text(cfg, "drivewayMaterial");
    if (SAME(kind, "sidewalk"))
        return text(cfg, "sidewalkMaterial");
    return text(get(property(app.lib.data, "site.paved"), kind), "material");
}
static const char *new_fence_style(Json *cfg) {
    return *app.site_preset.style ? app.site_preset.style : text(cfg, "fenceStyle");
}
static double default_fence_height(Json *cfg, const char *style) {
    Json *type = get(property(app.lib.data, "site.styles"), style);
    double height = number(type, "height", 72);
    return is(cfg, "fenceStyle", style) ? number(cfg, "fenceHeight", height) : height;
}
static double new_fence_height(Json *cfg) {
    if (app.site_preset.height > 0)
        return app.site_preset.height;
    return default_fence_height(cfg, new_fence_style(cfg));
}
typedef struct {
    Json *cfg;
    Setting *height;
    double previous;
    char style[32];
} NewFence;
static void new_fence_changed(HWND h, Json *changes, void *context) {
    NewFence *d = context;
    const char *style = text(changes, "style");
    if (*style && !SAME(style, d->style)) {
        snprintf(d->style, sizeof d->style, "%s", style);
        d->height->initial = default_fence_height(d->cfg, style);
        if (!get(changes, "height") || num(changes, "height") == d->previous) {
            unset(changes, "height");
            refresh_inspector_field(h, "height");
        }
    }
    d->previous = number(changes, "height", d->height->initial);
}
static void new_site_options(int cmd, bool reset) {
    if (!site_placement(cmd))
        return;
    bool fence = cmd == SITE_FENCE;
    const char *kind = paved_kind(cmd);
    char *custom = fence ? NULL : paving_override(kind);
    if (reset) {
        if (fence) {
            app.site_preset.style[0] = 0;
            app.site_preset.height = 0;
        } else if (custom)
            *custom = 0;
        return;
    }
    Json *cfg = site_prefs(plan()), *draft = node(OBJECT);
    const char *style = new_fence_style(cfg);
    double height = new_fence_height(cfg);
    bool drive = SAME(kind, "driveway"), walk = SAME(kind, "sidewalk");
    const char *width_key = drive ? "drivewayWidth" : walk ? "sidewalkWidth" : "pathWidth";
    const char *material_key = drive ? "drivewayMaterial" : "sidewalkMaterial";
    Setting f[4];
    int n = 0;
    if (fence) {
        setstr(draft, "style", style);
        f[n++] = (Setting){L"New fences", "style", L"Style", CHOICE, 0, 0, 0, fence_styles};
        f[n++] = (Setting){L"New fences", "height", L"Height", POSITIVE, height, 12, 144};
        f[n++] =
            (Setting){L"New fences", "_scope", L"Applies to", READ_FIELD, 0, 0, 0, "New fences this session"};
    } else {
        if (path_tool(cmd))
            f[n++] = (Setting){L"New paving",       "width",         L"Width",         POSITIVE,
                               num(cfg, width_key), drive ? 24 : 12, drive ? 600 : 240};
        setstr(draft, "material", new_paving_material(cfg, kind));
        f[n++] = (Setting){L"New paving",
                           "material",
                           L"Material",
                           CHOICE,
                           0,
                           0,
                           0,
                           NULL,
                           property(app.lib.data, "site.materials")};
        f[n++] = (Setting){L"New paving",
                           "_scope",
                           L"Applies to",
                           READ_FIELD,
                           0,
                           0,
                           0,
                           !custom          ? "Plan defaults"
                           : path_tool(cmd) ? "Plan width, session material"
                                            : "New objects this session"};
    }
    Inspector ui = {fence ? L"New Fence Settings" : L"New Paving Settings", draft, f, n};
    NewFence d = {cfg, f + 1, height};
    if (fence) {
        snprintf(d.style, sizeof d.style, "%s", style);
        ui.on_edit = new_fence_changed;
        ui.context = &d;
    }
    if (inspect_settings(&ui)) {
        if (fence) {
            if (!is(draft, "style", style)) {
                snprintf(app.site_preset.style, sizeof app.site_preset.style, "%s", text(draft, "style"));
                app.site_preset.height = 0;
            }
            if (get(draft, "height"))
                app.site_preset.height = num(draft, "height");
        } else {
            bool width = get(draft, "width") && fabs(num(cfg, width_key) - num(draft, "width")) > 1e-6;
            bool material = !is(draft, "material", new_paving_material(cfg, kind));
            if (custom && material)
                snprintf(custom, sizeof app.site_preset.material[0], "%s", text(draft, "material"));
            if (width || (!custom && material)) {
                Json *site = ensure(settings(plan()), "site", OBJECT);
                if (width)
                    setnum(site, width_key, num(draft, "width"));
                if (!custom && material)
                    setstr(site, material_key, text(draft, "material"));
                changed(true);
            }
        }
    }
    drop(cfg);
    drop(draft);
}

Json *site_create(Json *p, int cmd, Json *pts) {
    bool line = path_tool(cmd);
    bool open = line || cmd == SITE_LINE || cmd == SITE_SPLINE || cmd == SITE_BREAK || cmd == SITE_FENCE ||
                cmd == SITE_PROPERTY || (cmd >= SITE_WALL && cmd <= SITE_CURB_CURVE);
    if (count(pts) < (open ? 2 : 3))
        return NULL;
    Json *cfg = site_prefs(p), *o = NULL, *t = get(p, "terrain");
    if (cmd == SITE_BOUNDARY || cmd == SITE_LINE || cmd == SITE_HILL || cmd == SITE_VALLEY ||
        (cmd >= SITE_SPLINE && cmd <= SITE_HOLE)) {
        if (!t || t->kind != OBJECT)
            t = put(p, "terrain", initial_terrain(p));
        setbool(t, "cleared", false);
        if (cmd == SITE_BOUNDARY) {
            put(t, "perimeter", copy(pts));
            drop(cfg);
            return t;
        }
        if (cmd == SITE_BREAK)
            o = create(t, "breaks", NULL);
        else if (cmd == SITE_SPLINE || cmd == SITE_LINE || cmd == SITE_ELEVATION) {
            o = create(t, "lines", NULL);
            setnum(o, "z", 0);
            setbool(o, "closed", cmd == SITE_ELEVATION);
            setbool(o, "spline", cmd == SITE_SPLINE);
        } else {
            o = create(t, "modifiers", NULL);
            const char *k = cmd == SITE_HILL      ? "hill"
                            : cmd == SITE_VALLEY  ? "valley"
                            : cmd == SITE_FLAT    ? "flat"
                            : cmd == SITE_RAISED  ? "raised"
                            : cmd == SITE_LOWERED ? "lowered"
                                                  : "hole";
            setstr(o, "kind", k);
            const char *attr = cmd == SITE_HILL      ? "hillHeight"
                               : cmd == SITE_VALLEY  ? "valleyDepth"
                               : cmd == SITE_RAISED  ? "raisedHeight"
                               : cmd == SITE_LOWERED ? "loweredDepth"
                                                     : "";
            setnum(o, "height", num(cfg, attr));
            if (site_spline(cmd))
                setbool(o, "spline", true);
        }
    } else if (cmd == SITE_PROPERTY) {
        o = create(p, "propertyLines", NULL);
        setbool(o, "closed", count(pts) > 2);
        setbool(o, "showBearings", true);
    } else if (cmd == SITE_FENCE) {
        o = create(p, "fences", NULL);
        setstr(o, "style", new_fence_style(cfg));
        setnum(o, "height", new_fence_height(cfg));
        setnum(o, "postSpacing", number(cfg, "postSpacing", 96));
    } else if (cmd >= SITE_WALL && cmd <= SITE_CURB_CURVE) {
        bool curb = cmd >= SITE_CURB;
        const char *kind = curb ? "curb" : cmd >= SITE_RETAIN ? "retaining" : "wall";
        o = create(p, "terrainWalls", NULL);
        Json *type = get(property(app.lib.data, "site.walls"), kind);
        setstr(o, "kind", kind);
        setnum(o, "height", num(cfg, curb ? "curbHeight" : "terrainWallHeight"));
        setnum(o, "thickness", num(type, "thickness"));
        setstr(o, "material", text(type, "material"));
        setbool(o, "spline", cmd == SITE_WALL_CURVE || cmd == SITE_RETAIN_CURVE || cmd == SITE_CURB_CURVE);
    } else {
        o = create(p, "paved", NULL);
        const char *kind = paved_kind(cmd);
        Json *type = get(property(app.lib.data, "site.paved"), kind);
        bool drive = SAME(kind, "driveway"), walk = SAME(kind, "sidewalk");
        setstr(o, "kind", kind);
        setstr(o, "shape", line ? "line" : "area");
        setstr(o, "material", new_paving_material(cfg, kind));
        setnum(o, "width", num(cfg, drive ? "drivewayWidth" : walk ? "sidewalkWidth" : "pathWidth"));
        setnum(o, "raise", num(type, "raise"));
        setnum(o, "thickness",
               drive || walk || line ? num(cfg, drive  ? "drivewayThickness"
                                                : walk ? "sidewalkThickness"
                                                       : "pavingThickness")
                                     : num(type, "thickness"));
        setbool(o, "curb", drive && flag(cfg, "drivewayCurb"));
        setnum(o, "curbHeight", num(cfg, "curbHeight"));
        setbool(o, "spline", site_spline(cmd));
    }
    put(o, "pts", copy(pts));
    drop(cfg);
    if ((cmd == SITE_FENCE || cmd == SITE_PROPERTY || cmd == SITE_LINE || cmd == SITE_SPLINE) &&
        count(pts) >= 4 && dist(xy(at(pts, 0)), xy(at(pts, count(pts) - 1))) < .5) {
        setbool(o, "closed", true);
        remove_at(get(o, "pts"), count(pts) - 1);
    }
    return cmd == DRIVE || cmd == SIDEWALK ? join_section(p, o) : o;
}
static void finish_site(Json *pts) {
    int cmd = app.variant;
    Json *edit = node(OBJECT);
    bool height = cmd == SITE_LINE || cmd == SITE_SPLINE || cmd == SITE_ELEVATION;
    if (height) {
        V q = xy(at(pts, 0));
        if (cmd == SITE_ELEVATION && count(pts) == 4)
            q = mul(add(q, xy(at(pts, 2))), .5);
        setnum(edit, "z", site_default_elevation(q));
        Form form = {.title = L"Elevation"};
        field(&form, edit, "z", L"Elevation", DISTANCE);
        if (!ask(&form)) {
            drop(edit);
            return;
        }
    }
    Json *o = site_create(plan(), cmd, pts);
    if (o) {
        if (cmd == SITE_PROPERTY)
            setbool(o, "closed", count(pts) > count(get(o, "pts")));
        if (cmd == SITE_BOUNDARY)
            set_tool(SELECT_TOOL);
        if (height)
            site_last_elevation(num(edit, "z"));
        merge_fields(o, edit);
        select_one(o);
        changed(true);
    }
    drop(edit);
}
bool site_sketch(void) {
    return app.view == PLAN_VIEW && app.sketch_done == finish_site && !app.edit_mode;
}
bool site_closes(void) {
    return app.sketch_closed || app.variant == SITE_PROPERTY || app.variant == SITE_FENCE ||
           app.variant == SITE_LINE || app.variant == SITE_SPLINE;
}
void site_motion(V raw, WPARAM keys) {
    bool ctrl = (keys & MK_CONTROL) != 0 || keydown(VK_CONTROL),
         shift = (keys & MK_SHIFT) != 0 || keydown(VK_SHIFT);
    app.end = snap_position(raw, app.sketch != NULL, ctrl, keydown('S'), shift);
    if (count(app.sketch) >= 3 && site_closes() && dist(xy(at(app.sketch, 0)), raw) * tool_zoom() < 10) {
        app.end = app.snapped = xy(at(app.sketch, 0));
        app.snap_active = true;
        app.snap_kind = SNAP_END;
    }
}
void site_vertex(V raw, WPARAM keys) {
    site_motion(raw, keys);
    int n = count(app.sketch);
    V pos = app.end;
    if (n >= 3 && site_closes() && dist(pos, xy(at(app.sketch, 0))) * tool_zoom() < 10) {
        if (!app.sketch_closed)
            push(app.sketch, copy(at(app.sketch, 0)));
        sketch_key(VK_RETURN);
        return;
    }
    if (n && (dist(app.start, pos) < .5 || n >= 1024))
        return;
    if (!n)
        select_one(NULL);
    app.typed[0] = 0;
    sketch_point(v(round(pos.x * 1000) / 1000, round(pos.y * 1000) / 1000));
}
bool site_key(int key) {
    if (!site_sketch() || !app.sketch)
        return false;
    int n = count(app.sketch);
    if (key == VK_BACK || key == VK_DELETE) {
        if (*app.typed)
            app.typed[strlen(app.typed) - 1] = 0;
        else if (n > 1) {
            remove_at(app.sketch, n - 1);
            app.start = xy(at(app.sketch, n - 2));
            site_motion(app.mouse, 0);
        } else
            cancel_drag();
    } else if (key == VK_ESCAPE) {
        if (*app.typed)
            app.typed[0] = 0;
        else if (n >= (app.sketch_closed ? 3 : 2))
            sketch_key(VK_RETURN);
        else
            cancel_drag();
    } else if (key == VK_RETURN && *app.typed) {
        double len = 0;
        bool ok = read_field_number(app.typed, DISTANCE, units(plan()), &len);
        app.typed[0] = 0;
        if (ok && len >= .5 && len < 1e8) {
            V u = dist(app.end, app.start) > .001 ? unit(sub(app.end, app.start)) : v(1, 0);
            V p = add(app.start, mul(u, len));
            sketch_point(v(round(p.x * 1000) / 1000, round(p.y * 1000) / 1000));
            if (app.sketch)
                app.end = app.start;
        }
    } else if (key == VK_RETURN && n < (app.sketch_closed ? 3 : 2))
        cancel_drag();
    else
        return false;
    redraw();
    status();
    return true;
}
Json *site_preview(Json *pts) {
    int cmd = app.variant;
    Json *o = node(OBJECT), *result;
    put(o, "pts", copy(pts));
    setbool(o, "spline", site_spline(cmd));
    if (path_tool(cmd)) {
        Json *cfg = site_prefs(plan());
        const char *kind = paved_kind(cmd);
        setnum(o, "width",
               num(cfg, SAME(kind, "driveway")   ? "drivewayWidth"
                        : SAME(kind, "sidewalk") ? "sidewalkWidth"
                                                 : "pathWidth"));
        setstr(o, "shape", "line");
        result = site_polygon(o);
        drop(cfg);
    } else
        result = site_path(o, site_shape_tool(cmd));
    drop(o);
    return result;
}

bool site_draw(V a, V b) {
    if (!site_shape_tool(app.variant))
        return false;
    Json *pts = site_shape(app.variant, a, b);
    finish_site(pts);
    drop(pts);
    return true;
}
bool site_click(V p) {
    if (app.variant != SITE_SET_REF)
        return false;
    Json *t = terrain_edit();
    V q = snap_position(p, false, false, false, false);
    TerrainField *f = terrain_field(plan());
    double height = site_height(f, q, grade_height(plan()));
    terrain_free(f);
    setpt(t, "refPoint", q);
    setnum(t, "surfaceAt", round(height * 100) / 100);
    setstr(t, "elevationMode", "reference");
    set_tool(SELECT_TOOL);
    select_one(t);
    changed(true);
    return true;
}
static void cut_buildings(void) {
    Json *loops = site_footprints(plan());
    if (!count(loops)) {
        drop(loops);
        notice(L"No closed building footprint was found on the site floor.");
        return;
    }
    Json *t = terrain_edit(), *mods = ensure(t, "modifiers", ARRAY);
    bool any = false;
    EACH (loops, i) {
        Json *ring = at(loops, i);
        bool exists = false;
        EACH (mods, j)
            if (is(at(mods, j), "kind", "hole")) {
                Json *q = get(at(mods, j), "pts");
                bool same = count(q) == count(ring);
                EACH (ring, h)
                    if (dist(xy(at(q, h)), xy(at(ring, h))) > .001)
                        same = false;
                if (same)
                    exists = true;
            }
        if (exists)
            continue;
        Json *o = create(t, "modifiers", NULL);
        setstr(o, "kind", "hole");
        setnum(o, "height", 0);
        put(o, "pts", copy(ring));
        any = true;
    }
    drop(loops);
    if (any)
        changed(true);
}
bool site_command(int cmd) {
    if (cmd == NEW_SITE_OPTIONS || cmd == RESET_SITE_OPTIONS) {
        new_site_options(app.variant, cmd == RESET_SITE_OPTIONS);
        if (!visiting_specs())
            redraw();
        return true;
    }
    if (cmd == SITE_DELETE) {
        edit_command(SITE_CLEAR);
        return true;
    }
    if (cmd == SITE_CONTOURS) {
        Json *t = get(plan(), "terrain");
        if (!t || item_locked(t))
            return true;
        setbool(t, "showContours", !option(t, "showContours", true));
        changed(true);
        return true;
    }
    if (cmd == SITE_DEL_REF) {
        Json *t = get(plan(), "terrain");
        if (get(t, "refPoint")) {
            unset(t, "refPoint");
            if (is(t, "elevationMode", "reference"))
                setstr(t, "elevationMode", "auto");
            changed(true);
        }
        return true;
    }
    if (cmd == SITE_CUT_HOUSE) {
        cut_buildings();
        return true;
    }
    if (cmd == SITE_SET_REF) {
        show_site();
        start_variant(SITE_POINT, cmd, NULL);
        return true;
    }
    if (cmd == SITE_POINT) {
        show_site();
        set_tool(cmd);
        return true;
    }
    if (cmd != DRIVE && cmd != SIDEWALK && cmd != SITE_POLYGON && cmd != SITE_BOUNDARY && cmd != SITE_LINE &&
        cmd != SITE_HILL && cmd != SITE_VALLEY && (cmd < SITE_SPLINE || cmd > SITE_CURB_CURVE))
        return false;
    show_site();
    if (cmd == SITE_BOUNDARY && !get(plan(), "terrain")) {
        Json *t = terrain_edit();
        set_tool(SELECT_TOOL);
        select_one(t);
        changed(true);
        return true;
    }
    if (site_shape_tool(cmd))
        start_variant(RECT_TOOL, cmd, NULL);
    else {
        bool open = path_tool(cmd) || cmd == SITE_LINE || cmd == SITE_SPLINE || cmd == SITE_BREAK ||
                    cmd == SITE_PROPERTY || (cmd >= SITE_FENCE && cmd <= SITE_CURB_CURVE);
        int base = cmd >= SITE_BOUNDARY && cmd <= SITE_VALLEY ? cmd : open ? LINE_TOOL : RECT_TOOL;
        if (cmd == DRIVE || cmd == SIDEWALK)
            base = cmd;
        start_sketch(base, cmd, !open, finish_site, NULL);
    }
    return true;
}

const char fence_styles[] = "picket=Picket|privacy=Privacy board|split-rail=Split rail|chain-link=Chain "
                            "link|wrought-iron=Wrought iron|horizontal=Horizontal slat";
typedef struct {
    TerrainField *f;
    double depth, volume;
    bool follow;
    int triangles;
} GroundMeasure;
static void ground_measure(void *data, V a, V b, V c) {
    GroundMeasure *m = data;
    double area = fabs(cross(sub(b, a), sub(c, a))) * .5;
    double mean = (terrain_value(m->f, a) + terrain_value(m->f, b) + terrain_value(m->f, c)) / 3;
    m->volume += area * (m->depth + (m->follow ? 0 : mean - m->f->low));
    m->triangles++;
}
static void describe_terrain(Json *draft, Json *t, TerrainField *f) {
    const char *state = flag(t, "cleared")               ? "Cleared. Use Build Terrain to restore the surface."
                        : !f                             ? "No surface"
                        : terrain_outdated(&app.doc)     ? "Changed. Use Build Terrain to update the surface."
                        : option(t, "autoRebuild", true) ? "Up to date"
                                                         : "Up to date. Manual rebuild is on.";
    setstr(draft, "_status", state);
    Units u = units(plan());
    char lo[64], hi[64], s[200];
    if (f) {
        plan_length(lo, f->low, plan());
        plan_length(hi, f->high, plan());
        snprintf(s, sizeof s, "%s to %s", lo, hi);
        setstr(draft, "_range", s);
        GroundMeasure m = {.f = f, .depth = number(t, "skirt", 24), .follow = is(t, "skirtMode", "follow")};
        terrain_triangles(f, f->rings, ground_measure, &m);
        snprintf(s, sizeof s, "%d", m.triangles);
        setstr(draft, "_triangles", s);
        plan_length(lo, f->dx, plan());
        setstr(draft, "_size", lo);
        snprintf(s, sizeof s, u >= MM ? "%.1f m\xC2\xB3" : "%.1f cu yd",
                 u >= MM ? m.volume * .0254 * .0254 * .0254 : m.volume / 46656);
        setstr(draft, "_volume", s);
        plan_length(lo, f->datum, plan());
        setstr(draft, "_datum", lo);
    }
    Json *per = count(get(t, "perimeter")) >= 3 ? get(t, "perimeter") : f ? f->perimeter : NULL;
    if (per) {
        plan_length(lo, site_path_length(per, true), plan());
        setstr(draft, "_length", lo);
        format_area(lo, fabs(polygon_signed_area(per)), u);
        setstr(draft, "_area", lo);
        setnum(draft, "_edges", count(per));
        int outside = 0;
        const char *groups[] = {"paved", "propertyLines", "fences", "terrainWalls"};
        for (int k = 0; k < COUNT(groups); k++) {
            Json *list = get(plan(), groups[k]);
            EACH (list, i) {
                Json *a = get(at(list, i), "pts");
                EACH (a, j)
                    if (!in_outline(per, xy(at(a, j))) &&
                        site_project(per, true, xy(at(a, j)), NULL, NULL, NULL) > .0001) {
                        outside++;
                        break;
                    }
            }
        }
        setnum(draft, "_outside", outside);
    }
    setnum(draft, "_points", count(get(t, "points")));
    setnum(draft, "_lines", count(get(t, "lines")));
    setnum(draft, "_breaks", count(get(t, "breaks")));
    setnum(draft, "_mods", count(get(t, "modifiers")));
}

bool terrain_settings(void) {
    Json *t = get(plan(), "terrain"), *draft = initial_terrain(plan());
    if (t && t->kind == OBJECT)
        EACH (t, i) {
            Json *item = at(t, i);
            if (item->kind != ARRAY && item->kind != OBJECT && item->kind != NIL)
                put(draft, item->key, copy(item));
        }
    double grade = number(settings(plan()), "grade", number(get(plan(), "foundation"), "grade", -12));
    setnum(draft, "grade", grade);
    bool metric = units(plan()) >= MM, cleared = flag(t, "cleared");
    TerrainField *field = terrain_field(plan());
    describe_terrain(draft, t, field);
    V ref = get(t, "refPoint") ? pt(t, "refPoint") : field ? field->reference : v(0, 0);
    double z = field ? field->datum : 0, here = site_height(field, ref, num(draft, "grade"));
    terrain_free(field);
    Json *mats = property(app.lib.data, "site.materials");
    const Setting fields[] = {
        {L"Terrain", "grade", L"Finished grade", DISTANCE, -12, -120000, 120000},
        {L"Terrain", "elevationMode", L"Elevation reference", CHOICE, 0, 0, 0,
         "auto=Automatic|reference=Reference point|contour0=Zero contour|pad=Building pad elevation"},
        {L"Terrain", "datum", L"Building pad elevation", DISTANCE, z, -1e7, 1e7},
        {L"Terrain", "surfaceAt", L"Reference height", DISTANCE, num(draft, "grade"), -1e7, 1e7},
        {L"Terrain", "pad", L"Flatten under building", CHECK_BOX, 1},
        {L"Terrain", "padMargin", L"Pad margin", DISTANCE, 60, 0, 1e5},
        {L"Terrain", "clipBuilding", L"Cut around buildings", CHECK_BOX, 1},
        {L"Terrain", "automaticBounds", L"Automatic perimeter", CHECK_BOX, count(get(t, "perimeter")) < 3},
        {L"Terrain", "autoRebuild", L"Auto rebuild terrain", CHECK_BOX, 1},
        {L"Reference", "_status", L"Status", READ_FIELD},
        {L"Reference", "_range", L"Elevation range", READ_FIELD},
        {L"Reference", "_datum", L"Current pad elevation", READ_FIELD},
        {L"Reference", "_x", L"Reference X", DISTANCE, ref.x, -1e7, 1e7},
        {L"Reference", "_y", L"Reference Y", DISTANCE, ref.y, -1e7, 1e7},
        {L"Reference", "_outside", L"Items outside perimeter", READ_FIELD},
        {L"Reference", "_fit", L"Fit perimeter to building", CHECK_BOX},
        {L"Reference", "_rebuild", L"Rebuild on OK", CHECK_BOX},
        {L"Surface", "quality", L"Mesh quality", CHOICE, 0, 0, 0,
         "low=Low|medium=Medium|high=High|custom=Custom"},
        {L"Surface", "triangles", L"Custom triangle target", INTEGER, 32000, 200, 124000},
        {L"Surface", "smoothing", L"Surface smoothing", CHOICE, 0, 0, 0,
         "linear=Linear|low=Low|medium=Medium|high=High"},
        {L"Surface", "material", L"Material", CHOICE, 0, 0, 0, NULL, mats},
        {L"Surface", "skirtMaterial", L"Skirt material", CHOICE, 0, 0, 0, NULL, mats},
        {L"Surface", "skirt", L"Skirt depth", DISTANCE, 24, 0, 1e6},
        {L"Surface", "skirtMode", L"Skirt bottom", CHOICE, 0, 0, 0, "flat=Flat|follow=Follow terrain"},
        {L"Contours", "showContours", L"Show contours", CHECK_BOX, 1},
        {L"Contours", "contourInterval", L"Contour interval", POSITIVE, metric ? 250 / 25.4 : 12, .1, 1e6},
        {L"Contours", "primaryEvery", L"Primary every", INTEGER, metric ? 4 : 5, 1, 1000},
        {L"Contours", "contourOffset", L"Contour offset", DISTANCE, 0, -1e7, 1e7},
        {L"Contours", "labelContours", L"Label contours", CHECK_BOX, 1},
        {L"Contours", "labelSecondary", L"Label secondary", CHECK_BOX},
        {L"Contours", "highlightNegative", L"Highlight negative", CHECK_BOX},
        {L"Contours", "labelUnits", L"Label units", CHOICE, 0, 0, 0,
         "auto=Plan units|ft=Decimal feet|in=Feet and inches|m=Meters|mm=Millimeters"},
        {L"Contours", "contourSmoothing", L"Smoothing passes", INTEGER, 1, 0, 6},
        {L"Plan", "lineColor", L"Perimeter color", HEX_COLOR},
        {L"Plan", "lineWeight", L"Line weight", INTEGER, 2, 1, 12},
        {L"Plan", "linePattern", L"Line pattern", CHOICE, 2, 0, 0,
         "solid=Solid|dashed=Dashed|dash-dot=Dash-dot"},
        {L"Plan", "fill", L"Fill terrain", CHECK_BOX, 1},
        {L"Plan", "fillColor", L"Fill color", HEX_COLOR},
        {L"Plan", "showLabel", L"Show label", CHECK_BOX},
        {L"Plan", "labelText", L"Label", LABEL},
        {L"Plan", "description", L"Description", LABEL},
        {L"Plan", "comments", L"Comments", LABEL},
        {L"Measurements", "_length", L"Perimeter", READ_FIELD},
        {L"Measurements", "_area", L"Area", READ_FIELD},
        {L"Measurements", "_volume", L"Volume", READ_FIELD},
        {L"Measurements", "_edges", L"Perimeter edges", READ_FIELD},
        {L"Measurements", "_triangles", L"Surface triangles", READ_FIELD},
        {L"Measurements", "_size", L"Triangle size", READ_FIELD},
        {L"Elevation data", "_points", L"Elevation points", READ_FIELD},
        {L"Elevation data", "_lines", L"Lines and regions", READ_FIELD},
        {L"Elevation data", "_breaks", L"Terrain breaks", READ_FIELD},
        {L"Elevation data", "_mods", L"Modifiers and holes", READ_FIELD},
        {L"Elevation data", "_defaultContours", L"Reset contour spacing", CHECK_BOX},
        {L"Elevation data", "_remove", L"Remove elevation data", CHECK_BOX}};
    Inspector ui = {L"Terrain Specification", draft, fields, COUNT(fields)};
    bool ok = inspect_settings(&ui);
    if (ok) {
        if (fabs(num(draft, "grade") - grade) > .0001) {
            // A user-entered grade must survive the next foundation rebuild.
            Json *foundation = get(plan(), "foundation");
            double manual = num(draft, "grade");
            setnum(settings(plan()), "grade", manual);
            setbool(foundation, "gradeAuto", false);
            setnum(foundation, "grade", manual);
        }
        t = terrain_edit();
        if (!is(t, "material", text(draft, "material")))
            unset(get(plan(), "materials"), "terrain:surface");
        if (!is(t, "skirtMaterial", text(draft, "skirtMaterial")))
            unset(get(plan(), "materials"), "terrain:skirt");
        if (get(draft, "_x") || get(draft, "_y")) {
            setpt(t, "refPoint", v(number(draft, "_x", ref.x), number(draft, "_y", ref.y)));
            if (!is(draft, "elevationMode", "reference") && !get(draft, "surfaceAt"))
                setnum(draft, "surfaceAt", round(here * 100) / 100);
            setstr(draft, "elevationMode", "reference");
        }
        if (get(draft, "automaticBounds")) {
            if (flag(draft, "automaticBounds"))
                put(t, "perimeter", node(ARRAY));
            else if (count(get(t, "perimeter")) < 3) {
                Bounds b = site_bounds(plan());
                Json *a = put(t, "perimeter", node(ARRAY));
                push(a, point(b.lo));
                push(a, point(v(b.hi.x, b.lo.y)));
                push(a, point(b.hi));
                push(a, point(v(b.lo.x, b.hi.y)));
            }
        }
        EACH (draft, i) {
            Json *item = at(draft, i);
            if (item->key[0] != '_' && item->kind != ARRAY && item->kind != OBJECT &&
                !SAME(item->key, "automaticBounds") && !SAME(item->key, "grade") && !SAME(item->key, "cleared"))
                put(t, item->key, copy(item));
        }
        if (flag(draft, "_defaultContours")) {
            put(t, "contourInterval", node(NIL));
            put(t, "primaryEvery", node(NIL));
            unset(t, "customContours");
        } else if (num(t, "contourInterval") == 12 && number(t, "primaryEvery", 5) == 5)
            setbool(t, "customContours", true);
        if (flag(draft, "_remove")) {
            put(t, "points", node(ARRAY));
            put(t, "lines", node(ARRAY));
            put(t, "breaks", node(ARRAY));
            put(t, "modifiers", node(ARRAY));
        }
        if (flag(draft, "_fit"))
            fit_terrain(plan());
        if (flag(draft, "_rebuild") || flag(draft, "_fit"))
            terrain_rebuild(&app.doc);
        else if (cleared)
            setbool(t, "cleared", true);
    }
    drop(draft);
    return ok;
}
V gate_position(Json *fence, int i) {
    return site_path_at(get(fence, "pts"), flag(fence, "closed"), num(at(get(fence, "gates"), i), "s"), NULL);
}
int gate_hit(Json *fence, V q) {
    Json *gates = get(fence, "gates");
    int index = -1;
    double best = (handle_radius() + 3.5) / fmax(.002, tool_zoom());
    EACH (gates, i) {
        double distance = dist(q, gate_position(fence, i));
        if (distance <= best) {
            best = distance;
            index = i;
        }
    }
    return index;
}
bool drag_gate(Json *fence, V start, V end) {
    Json *gates = get(fence, "gates"), *pts = get(fence, "pts");
    int index = gate_hit(fence, start);
    if (index < 0)
        return false;
    bool closed = flag(fence, "closed");
    Json *gate = at(gates, index);
    double s, initial = num(gate, "s"), r = num(gate, "width") / 2, lo = r,
              hi = site_path_length(pts, closed) - r;
    site_project(pts, closed, end, &s, NULL, NULL);
    EACH (gates, i) {
        if (i == index)
            continue;
        Json *other = at(gates, i);
        double x = num(other, "s"), gap = r + num(other, "width") / 2;
        if (x < initial)
            lo = fmax(lo, x + gap);
        else
            hi = fmin(hi, x - gap);
    }
    if (hi < lo)
        return false;
    setnum(gate, "s", clamp(round(s), lo, hi));
    return true;
}
enum { FENCE_GATE_LIMIT = 250 };
typedef struct {
    double lo, hi;
} GateSpan;
static int gate_order(const void *a, const void *b) {
    double x = ((const GateSpan *)a)->lo, y = ((const GateSpan *)b)->lo;
    return (x > y) - (x < y);
}
// Search the open parts of each straight run. A gate cannot occupy a corner.
static GateSpan free_run(Json *pts, bool closed, Json *gates) {
    GateSpan used[FENCE_GATE_LIMIT], best = {0};
    if (count(gates) >= FENCE_GATE_LIMIT)
        return best;
    EACH (gates, i) {
        Json *g = at(gates, i);
        double s = num(g, "s"), half = .5 * num(g, "width");
        used[i] = (GateSpan){s - half, s + half};
    }
    qsort(used, (size_t)count(gates), sizeof *used, gate_order);
    int n = count(pts), k = 0;
    double start = 0;
    for (int i = 1; i < n + (closed && n >= 3); i++) {
        double end = start + dist(xy(at(pts, i - 1)), xy(at(pts, i % n)));
        while (k < count(gates) && used[k].hi <= start)
            k++;
        double lo = start;
        for (int j = k; j < count(gates) && used[j].lo < end; j++) {
            if (used[j].lo - lo > best.hi - best.lo)
                best = (GateSpan){lo, used[j].lo};
            lo = fmax(lo, used[j].hi);
        }
        if (end - lo > best.hi - best.lo)
            best = (GateSpan){lo, end};
        start = end;
    }
    return best;
}
static Json *next_gate(GateSpan span) {
    double available = span.hi - span.lo;
    if (available < 12)
        return NULL;
    Json *gate = node(OBJECT);
    double width = clamp(available - 12, 12, 42);
    setnum(gate, "s", clamp(round((span.hi + span.lo) * .5), span.lo + .5 * width, span.hi - .5 * width));
    setnum(gate, "width", width);
    return gate;
}
static bool valid_gates(Json *fence) {
    double total = site_path_length(get(fence, "pts"), flag(fence, "closed"));
    Json *gates = get(fence, "gates");
    EACH (gates, i) {
        Json *gate = at(gates, i);
        double s = num(gate, "s"), r = num(gate, "width") * .5;
        if (r < 6 || s < r - 1e-6 || s + r > total + 1e-6)
            return false;
        for (int j = 0; j < i; j++) {
            Json *other = at(gates, j);
            if (fabs(num(other, "s") - s) < r + .5 * num(other, "width") - 1e-6)
                return false;
        }
    }
    return true;
}
static Json *fence_style(Json *o) {
    return get(property(app.lib.data, "site.styles"), text(o, "style"));
}
typedef struct {
    Json *draft, *style, *names;
    int current;
    char length0[64], posts[64], gates[64];
} FenceEdit;
static void gate_selection(FenceEdit *e, HWND h, Json *changes, Json *gates, int index) {
    e->current = min(max(index, 0), count(gates) - 1);
    Json *gate = at(gates, e->current);
    char key[32];
    snprintf(key, sizeof key, "%d", e->current + 1);
    setstr(changes, "_gate", key);
    setnum(changes, "_center", num(gate, "s"));
    setnum(changes, "_width", number(gate, "width", 42));
    if (e->names->n != count(gates) || !gate || is(at(e->names, 0), "id", "0")) {
        while (count(e->names))
            remove_at(e->names, count(e->names) - 1);
        if (!gate)
            setstr(list_row(e->names, "No gates", NULL), "id", "0");
        EACH (gates, i) {
            char label[40];
            snprintf(key, sizeof key, "%d", i + 1);
            snprintf(label, sizeof label, "Gate %d", i + 1);
            setstr(list_row(e->names, label, NULL), "id", key);
        }
    }
    if (h) {
        refresh_inspector_field(h, "_gate");
        refresh_inspector_field(h, "_center");
        refresh_inspector_field(h, "_width");
    }
}
static void fence_edited(HWND h, Json *changes, void *context) {
    FenceEdit *e = context;
    Json *draft = e->draft, *style = fence_style(changes);
    if (style && style != e->style) {
        if (number(changes, "height", num(draft, "height")) == num(e->style, "height")) {
            setnum(changes, "height", num(style, "height"));
            refresh_inspector_field(h, "height");
        }
        e->style = style;
    }
    bool closed = option(changes, "closed", flag(draft, "closed"));
    Json *gates = get(changes, "gates");
    if (!gates)
        gates = put(changes, "gates", copy(get(draft, "gates")));
    if (!gates)
        gates = put(changes, "gates", node(ARRAY));
    Json *gate = at(gates, e->current);
    if (gate) {
        if (get(changes, "_center"))
            setnum(gate, "s", num(changes, "_center"));
        if (get(changes, "_width"))
            setnum(gate, "width", num(changes, "_width"));
    }
    int selected = get(changes, "_gate") ? atoi(text(changes, "_gate")) - 1 : e->current;
    if (flag(changes, "_addGate") || flag(changes, "_newGate")) {
        Json *item = next_gate(free_run(get(draft, "pts"), closed, gates));
        if (item) {
            push(gates, item);
            selected = count(gates) - 1;
        }
    }
    bool removed = gate && flag(changes, "_removeGate");
    if (removed)
        remove_at(gates, e->current);
    if (removed || selected != e->current)
        gate_selection(e, h, changes, gates, selected);
    // Calculate the live quantities from the same post layout used by the model.
    Json *preview = copy(draft);
    put(preview, "gates", copy(gates));
    setnum(preview, "postSpacing", number(changes, "postSpacing", number(draft, "postSpacing", 96)));
    setbool(preview, "closed", closed);
    FenceLayout layout = fence_layout(preview);
    plan_length(e->length0, layout.length, plan());
    if (layout.limited)
        strcpy(e->posts, "Too many posts");
    else
        snprintf(e->posts, sizeof e->posts, "%d", layout.n);
    if (!valid_gates(preview))
        strcpy(e->gates, "Check gate positions");
    else
        snprintf(e->gates, sizeof e->gates, "%d", count(gates));
    free_fence(&layout);
    drop(preview);
    refresh_inspector_field(h, "_length");
    refresh_inspector_field(h, "_posts");
    refresh_inspector_field(h, "_count");
    GateSpan span = free_run(get(draft, "pts"), closed, gates);
    enable_inspector_field(h, "_newGate", span.hi - span.lo >= 12);
    enable_inspector_field(h, "_addGate", span.hi - span.lo >= 12);
    const char *keys[] = {"_gate", "_center", "_width", "_removeGate"};
    for (int i = 0; i < COUNT(keys); i++)
        enable_inspector_field(h, keys[i], count(gates) > 0);
}
static bool fence_properties(Json *draft, const Setting *common, int n) {
    Json *gates = ensure(draft, "gates", ARRAY), *style = fence_style(draft);
    // Inline and multi-selection edits use a stable key for each gate.
    typedef struct {
        char key[3][32];
        wchar_t label[3][48];
    } GateEntry;
    int existing = count(gates);
    Json *added = next_gate(free_run(get(draft, "pts"), flag(draft, "closed"), gates));
    int ng = existing + (added != NULL);
    GateEntry *entry = ng ? resize(NULL, (size_t)ng * sizeof *entry) : NULL;
    Setting *f = resize(NULL, ((size_t)n + 3 * ng) * sizeof *f);
    memcpy(f, common, (size_t)n * sizeof *f);
    const wchar_t *names[] = {L"Include gate", L"Center from start", L"Gate width"};
    for (int i = 0; i < ng; i++) {
        GateEntry *g = entry + i;
        Json *gate = i == existing ? added : at(gates, i);
        for (int k = 0; k < 3; k++) {
            snprintf(g->key[k], sizeof g->key[k], "gate%d_%d", i, k);
            swprintf(g->label[k], COUNT(g->label[k]), L"%d. %ls", i + 1, names[k]);
            if (!k)
                setbool(draft, g->key[k], i < existing);
            else
                setnum(draft, g->key[k], num(gate, k == 1 ? "s" : "width"));
            f[n++] = (Setting){
                L"Gates", g->key[k],       g->label[k],       !k ? CHECK_BOX : k == 1 ? DISTANCE : POSITIVE,
                0,        k == 2 ? 12 : 0, k == 2 ? 240 : 1e7};
        }
    }
    Inspector ui = {L"Fence Specification", draft, f, n};
    bool ok = inspect_settings(&ui);
    if (ok) {
        if (style != fence_style(draft) && num(draft, "height") == num(style, "height"))
            setnum(draft, "height", num(fence_style(draft), "height"));
        for (int i = ng - 1; i >= 0; i--) {
            GateEntry *g = entry + i;
            if (!flag(draft, g->key[0])) {
                if (i < existing)
                    remove_at(gates, i);
                continue;
            }
            Json *gate = i == existing ? push(gates, node(OBJECT)) : at(gates, i);
            setnum(gate, "s", num(draft, g->key[1]));
            setnum(gate, "width", num(draft, g->key[2]));
        }
    }
    drop(added);
    free(entry);
    free(f);
    return ok;
}
static void edit_fence(Json *o) {
    if (count(get(o, "gates")) > FENCE_GATE_LIMIT) {
        notice(L"This fence has too many gates for the editor.");
        return;
    }
    Json *draft = copy(o);
    FenceEdit e = {.draft = draft, .names = node(ARRAY)};
    Setting f[16] = {{L"Fence", "style", L"Style", CHOICE, 0, 0, 0, fence_styles},
                     {L"Fence", "height", L"Height", POSITIVE, 72, 1, 600},
                     {L"Fence", "postSpacing", L"Maximum post spacing", POSITIVE, 96, 12, 1200}};
    int n = 3;
    if (count(get(draft, "pts")) >= 3)
        f[n++] = (Setting){L"Fence", "closed", L"Closed fence", CHECK_BOX};
    int common = n;
    f[n++] = (Setting){L"Fence", "_length", L"Length", READ_FIELD, 0, 0, 0, e.length0};
    f[n++] = (Setting){L"Fence", "_posts", L"Posts", READ_FIELD, 0, 0, 0, e.posts};
    f[n++] = (Setting){L"Fence", "_count", L"Gates", READ_FIELD, 0, 0, 0, e.gates};
    f[n++] = (Setting){L"Fence", "_addGate", L"Longest open run", ACTION_FIELD, 0, 0, 0, "Add Gate"};
    f[n++] = (Setting){L"Gates", "_gate", L"Gate", CHOICE, 0, 0, 0, NULL, e.names};
    f[n++] = (Setting){L"Gates", "_center", L"Center from start", DISTANCE, 0, 0, 1e7};
    f[n++] = (Setting){L"Gates", "_width", L"Gate width", POSITIVE, 42, 12, 240};
    f[n++] = (Setting){L"Gates", "_newGate", L"Longest open run", ACTION_FIELD, 0, 0, 0, "Add Gate"};
    f[n++] = (Setting){L"Gates", "_removeGate", L"Selected gate", ACTION_FIELD, 0, 0, 0, "Remove Gate"};
    f[n++] = (Setting){L"Gates", "_count", L"Gates", READ_FIELD, 0, 0, 0, e.gates};
    Inspector ui = {L"Fence Specification", draft, f, n, .context = &e, .on_edit = fence_edited};
    for (;;) {
        e.style = fence_style(draft);
        if (!visiting_specs())
            gate_selection(&e, NULL, draft, get(draft, "gates"), e.current);
        if (!(visiting_specs() ? fence_properties(draft, f, common) : inspect_settings(&ui)))
            break;
        if (!valid_gates(draft)) {
            notice(L"Keep each gate on the fence and leave space between gates.");
            if (visiting_specs())
                break;
            ui.initial_page = L"Gates";
            continue;
        }
        if (count(get(draft, "gates")))
            put(o, "gates", copy(get(draft, "gates")));
        else
            unset(o, "gates");
        setstr(o, "style", text(draft, "style"));
        setnum(o, "height", num(draft, "height"));
        setnum(o, "postSpacing", num(draft, "postSpacing"));
        setbool(o, "closed", flag(draft, "closed"));
        changed(true);
        break;
    }
    drop(e.names);
    drop(draft);
}
typedef struct {
    Json *item, *cfg;
    Setting *vertical;
    bool wall, line;
    char kind[64], area[64], length0[64], grade[128];
    double last;
} SiteFeature;
static double feature_level(SiteFeature *e, const char *kind) {
    if (e->wall)
        return num(e->cfg, SAME(kind, "curb") ? "curbHeight" : "terrainWallHeight");
    Json *def = get(property(app.lib.data, "site.paved"), kind);
    return fabs(num(def, "raise"));
}
static void site_feature_changed(HWND h, Json *changes, void *context) {
    SiteFeature *e = context;
    const char *kind = get(changes, "kind") ? text(changes, "kind") : text(e->item, "kind");
    bool pond = SAME(kind, "pond"), drive = SAME(kind, "driveway") || SAME(kind, "sidewalk");
    const char *key = e->vertical->path;
    if (!SAME(kind, e->kind)) {
        snprintf(e->kind, sizeof e->kind, "%s", kind);
        double level = feature_level(e, kind);
        if (!get(changes, key) || num(changes, key) == e->last) {
            setnum(changes, key, level);
            refresh_inspector_field(h, key);
        }
    }
    e->last = number(changes, key, e->last);
    e->vertical->min = pond ? 6 : 0;
    bool curb = option(changes, "curb", flag(e->item, "curb"));
    enable_inspector_field(h, "curb", drive);
    enable_inspector_field(h, "curbHeight", drive && curb);
    Json *feature = copy(e->item);
    merge_fields(feature, changes);
    if (e->line || e->wall) {
        plan_length(e->length0, site_run_length(feature), plan());
        refresh_inspector_field(h, "_length");
    }
    if (!e->wall) {
        Json *ring = site_polygon(feature);
        format_area(e->area, fabs(polygon_signed_area(ring)), units(plan()));
        refresh_inspector_field(h, "_area");
        drop(ring);
    }
    strcpy(e->grade, e->wall ? (SAME(kind, "retaining") ? "Height above the high side" : "Height above terrain")
                     : pond  ? "Depth below water"
                     : drive && e->line ? "Level across its width"
                                        : "Height above terrain");
    refresh_inspector_field(h, "_grade");
    drop(feature);
}
static void site_feature_editor(Json *o, bool wall) {
    Json *defs = property(app.lib.data, "site.paved"), *def = get(defs, text(o, "kind"));
    bool feature = flag(def, "feature"), line = !wall && is(o, "shape", "line");
    Json *options = node(ARRAY), *materials = copy(property(app.lib.data, "site.materials"));
    if (!wall)
        EACH (defs, i) {
            Json *type = at(defs, i);
            if (feature ? !flag(type, "feature") : line ? flag(type, "feature") : SAME(type->key, "path"))
                continue;
            setstr(list_row(options, text(type, "label"), NULL), "id", type->key);
        }
    const char *mat = site_surface(plan(), o);
    if (!find_id(materials, mat)) {
        Json *m = material_def(app.lib, plan(), mat);
        setstr(list_row(materials, *text(m, "name") ? text(m, "name") : mat, NULL), "id", mat);
    }
    Json *initial = copy(o), *draft = node(OBJECT), *cfg = site_prefs(plan());
    setstr(initial, "material", mat);
    bool pond = is(o, "kind", "pond");
    double level = wall ? num(o, "height") : number(o, "raise", num(def, "raise"));
    if (pond)
        level = fabs(level);
    if (!wall)
        setnum(initial, "_height", level);
    Setting f[13];
    int n = 0;
    if (wall)
        f[n++] = (Setting){L"General", "kind", L"Type", CHOICE,
                           0,          0,      0,       "wall=Wall|curb=Curb|retaining=Retaining wall"};
    else
        f[n++] = (Setting){L"General", "kind", L"Type", CHOICE, 0, 0, 0, NULL, options};
    SiteFeature edit = {o, cfg, f + n, wall, line, .last = level};
    snprintf(edit.kind, sizeof edit.kind, "%s", text(o, "kind"));
    f[n++] = (Setting){L"General",
                       wall ? "height" : "_height",
                       wall ? L"Height" : L"Height or pond depth",
                       DISTANCE,
                       level,
                       pond ? 6 : 0,
                       wall ? 2400 : 120};
    if (line)
        f[n++] = (Setting){L"General", "width", L"Width", POSITIVE, 48, 6, 1200};
    f[n++] = (Setting){L"General", "thickness", L"Thickness", POSITIVE, 4, wall ? 2 : .5, wall ? 48 : 24};
    f[n++] = (Setting){L"General", "material", L"Material", CHOICE, 0, 0, 0, NULL, materials};
    f[n++] = (Setting){L"General", "spline",
                       line   ? L"Smooth centerline"
                       : wall ? L"Smooth curve"
                              : L"Smooth outline",
                       CHECK_BOX};
    if (!wall)
        f[n++] = (Setting){L"General", "label", L"Label", LABEL};
    if (line) {
        f[n++] = (Setting){L"General", "curb", L"Curbs", CHECK_BOX};
        f[n++] = (Setting){L"General", "curbHeight", L"Curb height", POSITIVE, 6, 1, 24};
    }
    if (!wall)
        f[n++] = (Setting){L"Measurements", "_area", L"Area", READ_FIELD, 0, 0, 0, edit.area};
    if (wall || line)
        f[n++] = (Setting){L"Measurements", "_length", L"Length", READ_FIELD, 0, 0, 0, edit.length0};
    f[n++] = (Setting){L"Measurements", "_grade", L"Elevation", READ_FIELD, 0, 0, 0, edit.grade};
    Inspector ui = {wall ? L"Terrain Wall Specification" : L"Terrain Feature Specification",
                    draft,
                    f,
                    n,
                    .defaults = initial,
                    .context = &edit,
                    .on_edit = site_feature_changed};
    if (inspect_settings(&ui)) {
        const char *kind = get(draft, "kind") ? text(draft, "kind") : text(o, "kind");
        if (!is(o, "kind", kind) && !get(draft, wall ? "height" : "_height"))
            setnum(draft, wall ? "height" : "_height", feature_level(&edit, kind));
        if (!wall && get(draft, "_height")) {
            double x = num(draft, "_height");
            setnum(draft, "raise", SAME(kind, "pond") ? -fabs(x) : x);
            unset(draft, "_height");
        }
        if (get(draft, "material") && !is(draft, "material", mat)) {
            char key[768];
            int written = snprintf(key, sizeof key, "%s:surface", id(o));
            if (written > 0 && written < COUNT(key))
                unset(get(plan(), "materials"), key);
        }
        merge_fields(o, draft);
        if (line && is(o, "kind", "path"))
            unset(o, "curb");
        changed(true);
    }
    drop(options);
    drop(materials);
    drop(initial);
    drop(draft);
    drop(cfg);
}
bool site_specification(Json *o) {
    if (!o)
        return false;
    const char *group = entity_group(plan(), o);
    if (SAME(group, "terrain")) {
        if (terrain_settings())
            changed(true);
        return true;
    }
    if (SAME(group, "fences")) {
        edit_fence(o);
        return true;
    }
    if (SAME(group, "paved") || SAME(group, "terrainWalls")) {
        site_feature_editor(o, SAME(group, "terrainWalls"));
        return true;
    }
    Setting f[12];
    int n = 0;
    const wchar_t *title = L"Site Specification";
    if (SAME(group, "propertyLines")) {
        if (!visiting_specs() && count(get(o, "pts")) <= 1024) {
            survey_parcel(o);
            return true;
        }
        title = L"Property Line Specification";
        f[n++] = (Setting){L"Property", "label", L"Label", LABEL};
        if (count(get(o, "pts")) >= 3)
            f[n++] = (Setting){L"Property", "closed", L"Closed parcel", CHECK_BOX, 1};
        f[n++] = (Setting){L"Property", "showBearings", L"Show bearings", CHECK_BOX, 1};
        f[n++] = (Setting){L"Property", "setback", L"Setback", DISTANCE, 0, 0, 2400};
    } else if (SAME(group, "points") || SAME(group, "lines")) {
        title = L"Elevation Specification";
        f[n++] = (Setting){L"Elevation", "z", L"Elevation", DISTANCE, 0, -1e7, 1e7};
        if (SAME(group, "lines")) {
            if (count(get(o, "pts")) >= 3)
                f[n++] = (Setting){L"Elevation", "closed", L"Level region", CHECK_BOX};
            f[n++] = (Setting){L"Elevation", "spline", L"Smooth curve", CHECK_BOX};
        } else {
            f[n++] = (Setting){L"Elevation", "p.x", L"X", DISTANCE, 0, -1e7, 1e7};
            f[n++] = (Setting){L"Elevation", "p.y", L"Y", DISTANCE, 0, -1e7, 1e7};
        }
    } else if (SAME(group, "modifiers")) {
        title = L"Terrain Region Specification";
        f[n++] =
            (Setting){L"Region", "kind",
                      L"Type",   CHOICE,
                      0,         0,
                      0,         "hill=Hill|valley=Valley|flat=Flat|raised=Raised|lowered=Lowered|hole=Hole"};
        f[n++] = (Setting){L"Region", "height", L"Height or depth", DISTANCE, 0, 0, 1e6};
        if (get(o, "c"))
            f[n++] = (Setting){L"Region", "r", L"Radius", POSITIVE, 12, .1, 1e6};
        else
            f[n++] = (Setting){L"Region", "spline", L"Smooth curve", CHECK_BOX};
        f[n++] = (Setting){L"Region", "autoLevel", L"Use average when flat", CHECK_BOX,
                           !get(o, "elevation") || get(o, "elevation")->kind == NIL};
        f[n++] = (Setting){L"Region", "elevation", L"Flat elevation", DISTANCE, 0, -1e7, 1e7};
    } else if (SAME(group, "breaks")) {
        title = L"Terrain Break Specification";
        f[n++] = (Setting){L"Break", "spline", L"Smooth curve", CHECK_BOX};
    } else
        return false;
    Inspector ui = {title, o, f, n};
    if (inspect_settings(&ui)) {
        if (get(o, "autoLevel")) {
            if (flag(o, "autoLevel"))
                unset(o, "elevation");
            else if (!isfinite(number(o, "elevation", NAN)))
                setnum(o, "elevation", 0);
            unset(o, "autoLevel");
        }
        changed(true);
    }
    return true;
}
