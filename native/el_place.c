#include "desktop.h"

enum Use {
    SKIP_SPACE,
    PORCH_SPACE,
    GARAGE_SPACE,
    KITCHEN_SPACE,
    BATH_SPACE,
    LAUNDRY_SPACE,
    CLOSET_SPACE,
    HALL_SPACE,
    DINING_SPACE,
    BED_SPACE,
    LIVING_SPACE,
    UTILITY_SPACE,
    GENERAL_SPACE
};
enum Fixture { NO_FIXTURE, BASE_UNIT, SINK_UNIT, TALL_UNIT, FRIDGE_UNIT, RANGE_UNIT, DRYER_UNIT, WASHER_UNIT };
static bool words(const char *s, const char *keys) {
    for (const char *p = keys; *p;) {
        size_t n = strcspn(p, "|");
        for (const char *x = s; *x; x++)
            if (!_strnicmp(x, p, n))
                return true;
        p += n;
        if (*p)
            p++;
    }
    return false;
}
static int usage(Json *p, Json *tag) {
    const char *kind = room_kind(app.lib, p, tag);
    if (SAME(kind, "exterior") || SAME(kind, "open-below") || SAME(kind, "attic"))
        return SKIP_SPACE;
    if (SAME(kind, "porch"))
        return PORCH_SPACE;
    if (SAME(kind, "garage"))
        return GARAGE_SPACE;
    const char *keys[] = {"kitchen",
                          "bath|powder|toilet|shower|wc",
                          "laundry",
                          "closet|pantry|wic|storage",
                          "hall|corridor|foyer|entry|vestibule",
                          "dining|nook|breakfast",
                          "bed|primary|master|guest|nursery",
                          "living|family|great|den|media|rec|lounge",
                          "utility|mechanical|furnace"};
    for (int i = 0; i < COUNT(keys); i++)
        if (words(text(tag, "type"), keys[i]) || words(room_name(app.lib, p, tag), keys[i]))
            return KITCHEN_SPACE + i;
    return GENERAL_SPACE;
}
static bool wet(int u) {
    return u == BATH_SPACE || u == LAUNDRY_SPACE || u == GARAGE_SPACE || u == UTILITY_SPACE;
}
static int fixture_kind(Json *o) {
    if (num(o, "elevation") > 8)
        return NO_FIXTURE;
    const char *key = text(o, "catalogId");
    if (words(key, "fridge|refrigerator|freezer"))
        return FRIDGE_UNIT;
    if (words(key, "hood|microwave|dishwasher"))
        return NO_FIXTURE;
    if (!cabinet_type(o)) {
        if (words(key, "-range|-oven") && !words(key, "wood-stove"))
            return RANGE_UNIT;
        if (words(key, "dryer"))
            return DRYER_UNIT;
        if (words(key, "washer|washing-machine"))
            return WASHER_UNIT;
        return NO_FIXTURE;
    }
    if (num(o, "height") > 60)
        return TALL_UNIT;
    if (num(o, "height") < 24 || num(o, "height") > 44)
        return NO_FIXTURE;
    return words(key, "sink|vanity") || (*text(get(o, "props"), "sink") && !is(get(o, "props"), "sink", "none"))
               ? SINK_UNIT
               : BASE_UNIT;
}
static bool valid_host(Json *w) {
    return !is(w, "kind", "divider") && !is(w, "kind", "railing") && !is(w, "kind", "deck-railing") &&
           !is(w, "kind", "slab-footing");
}
static Json *catalog(const char *key) {
    return get(get(app.lib.data, "items"), key);
}
typedef struct {
    Json *p, *level, *cfg;
    const Faces *faces;
    int before;
    bool automatic;
} Context;
typedef struct {
    Json *w, *cab;
    V point, n;
    double distance, x;
    int room;
    bool exterior;
} Mount;
static Mount mount_near(Context *ctx, V p, double radius) {
    Json *walls = get(ctx->p, "walls");
    Mount m = {.distance = radius, .room = -1};
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", id(ctx->level)) || !valid_host(w))
            continue;
        V u = unit(vec(w)), delta = sub(p, pt(w, "a"));
        double x = dot(delta, u), len = length(vec(w));
        if (x <= 0 || x >= len || len < 2)
            continue;
        double h = num(w, "thickness") * .5, d = cross(u, delta), gap = fabs(d) - h;
        if (gap > m.distance)
            continue;
        x = clamp(round(x), 1, len - 1);
        V n = mul(perp(u), d < 0 ? -1 : 1), q = add(along(w, x), mul(n, h));
        int r = room_at(ctx->faces, add(q, mul(n, 6)));
        const char *kind = r < 0 ? "exterior" : room_kind(app.lib, ctx->p, ctx->faces->room[r].tag);
        m = (Mount){w, NULL, q, n, gap, x, r, SAME(kind, "exterior") || SAME(kind, "porch")};
    }
    return m;
}
static Json *counter_at(Context *ctx, Mount m) {
    Json *objs = get(ctx->p, "objects");
    EACH (objs, i) {
        Json *o = at(objs, i);
        int k = fixture_kind(o);
        if ((k != BASE_UNIT && k != SINK_UNIT) || !is(o, "levelId", id(ctx->level)))
            continue;
        Cabinet c = cabinet(ctx->p, o);
        V r = sub(m.point, sub(c.center, mul(c.d, c.depth * .5)));
        if (dot(c.d, m.n) > .9 && fabs(dot(r, c.d)) <= 4 && fabs(dot(r, c.u)) <= c.width * .5)
            return o;
    }
    return NULL;
}
static Mount cabinet_side(Context *ctx, V p) {
    Mount best = {.distance = 8};
    Json *objs = get(ctx->p, "objects");
    EACH (objs, i) {
        Json *o = at(objs, i);
        if (!cabinet_type(o) || !is(o, "levelId", id(ctx->level)))
            continue;
        Cabinet c = cabinet(ctx->p, o);
        for (int j = 0; j < 3; j++) {
            V n = j == 2 ? mul(c.d, -1) : mul(c.u, j ? -1 : 1), u = perp(n);
            double half = (j == 2 ? c.width : c.depth) * .5, depth = (j == 2 ? c.depth : c.width) * .5;
            V mid = add(c.center, mul(n, depth)), d = sub(p, mid);
            double out = dot(d, n);
            if (out < -1 || out > best.distance || fabs(dot(d, u)) > half || half < 3)
                continue;
            V spot = add(mid, mul(u, clamp(dot(d, u), 3 - half, half - 3))), probe = add(spot, mul(n, .75));
            if (mount_near(ctx, probe, 1.5).w)
                continue;
            bool blocked = false;
            EACH (objs, k) {
                Json *other = at(objs, k);
                if (k == i || !cabinet_type(other) || !is(other, "levelId", id(ctx->level)))
                    continue;
                Cabinet a = cabinet(ctx->p, other);
                if (fabs(dot(sub(probe, a.center), a.u)) < a.width * .5 &&
                    fabs(dot(sub(probe, a.center), a.d)) < a.depth * .5) {
                    blocked = true;
                    break;
                }
            }
            if (!blocked)
                best = (Mount){.cab = o, .point = spot, .n = n, .distance = out};
        }
    }
    return best;
}
static bool conflict(Context *ctx, Mount m, Json *it, double center) {
    Json *ops = get(ctx->p, "openings");
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!is(o, "wallId", id(m.w)) ||
            fabs(m.x - num(o, "offset")) >= (num(it, "width") + num(o, "width")) * .5 + 1)
            continue;
        double h = .5 * num(it, "height");
        if (!is(o, "kind", "window") ||
            (center + h > num(o, "sill") - .5 && center - h < num(o, "sill") + num(o, "height") + .5))
            return true;
    }
    return false;
}
bool drag_device(Json *o, V pos) {
    if (!is(device_meta(o), "mount", "wall"))
        return false;
    Context ctx = {plan(), floor_data(), get(settings(plan()), "electrical"), &app.faces, 0};
    Mount m = mount_near(&ctx, pos, 36);
    if (!m.w || conflict(&ctx, m, o, num(o, "elevation") + num(o, "height") * .5))
        return false;
    attach_device(o, m.w, cross(vec(m.w), m.n) < 0 ? -1 : 1, m.x);
    return true;
}
static Json *place(Context *ctx, Json *it, const char *slot, V q, double rotation, bool preview) {
    if (!it || flag(get(ctx->p, "layerLocks"), text(it, "layer")))
        return NULL;
    if (ctx->automatic && count(get(ctx->p, "objects")) - ctx->before >= 4096)
        return NULL;
    Json *o;
    if (preview) {
        o = node(OBJECT);
        setstr(o, "catalogId", id(it));
        setstr(o, "levelId", id(ctx->level));
        setxy(o, q);
        setnum(o, "rotation", rotation);
        const char *fields[] = {"width", "depth", "height", "elevation"};
        for (int i = 0; i < COUNT(fields); i++)
            setnum(o, fields[i], num(it, fields[i]));
        if (get(it, "defaultProps"))
            put(o, "props", copy(get(it, "defaultProps")));
    } else
        o = new_item(ctx->p, ctx->level, it, q, rotation);
    if (slot)
        device_defaults(ctx->p, o, slot);
    return o;
}
static double ceiling_height(Context *ctx, V q) {
    int i = room_at(ctx->faces, q);
    double h = num(ctx->level, "height");
    if (i < 0)
        return h;
    Json *tag = ctx->faces->room[i].tag, *c = get(tag, "ceiling");
    if (is(c, "type", "vaulted") || is(c, "type", "cathedral")) {
        double floor_z = 0, top = ceiling_at(app.lib, ctx->p, ctx->level, ctx->faces, q, &floor_z);
        return top - floor_z;
    }
    return room_low_ceiling(ctx->faces, i, h) - room_floor_offset(tag);
}
static Json *placed_free(Context *ctx, Json *it, const char *slot, V q, double rotation, bool preview) {
    Json *o = place(ctx, it, slot, q, rotation, preview);
    if (o && is(it, "mount", "ceiling"))
        setnum(o, "elevation", fmax(0, ceiling_height(ctx, q) - num(o, "height")));
    if (o && is(it, "id", "el-added-light"))
        setnum(o, "elevation", fmax(0, fmax(12, ceiling_height(ctx, q) - 12) - num(o, "height") * .5));
    return o;
}
static Json *placed_on(Context *ctx, Json *it, const char *slot, Mount m, double center, bool preview) {
    if (!it || (m.w && conflict(ctx, m, it, center)))
        return NULL;
    V pos = add(m.point, mul(m.n, num(it, "depth") * .5));
    Json *o = place(ctx, it, slot, pos, atan2(-m.n.x, m.n.y), preview);
    if (!o)
        return NULL;
    if (m.w)
        attach_device(o, m.w, cross(vec(m.w), m.n) < 0 ? -1 : 1, m.x);
    setnum(o, "elevation", fmax(0, center - num(o, "height") * .5));
    return o;
}
static Json *place_device(Json *p, Json *level, const Faces *faces, V q, int cmd, Json *item, bool preview,
                          const PaintHit *hit) {
    if (!faces || !level)
        return NULL;
    Json *cfg = get(settings(p), "electrical");
    Context ctx = {p, level, cfg, faces, 0};
    bool use = option(cfg, "useDefaultHeights", true);
    bool specific = cmd < EL_OUTLET || cmd > EL_ADD_LIGHT;
    if (cmd == EL_ADD_LIGHT || (specific && !is(item, "mount", "wall")))
        return placed_free(&ctx, item, NULL, q, app.placement_angle, preview);
    Mount m = mount_near(&ctx, q, hit ? 6 : cmd == EL_LIGHT ? 8 : 14);
    const char *slot = NULL;
    bool light = cmd == EL_LIGHT, sw = cmd == EL_SWITCH;
    if (!m.w && !light && !specific)
        m = cabinet_side(&ctx, q);
    if (!m.w && !m.cab) {
        if (specific)
            return placed_free(&ctx, item, NULL, q, app.placement_angle, preview);
        if (sw || hit)
            return NULL;
        int room = room_at(faces, q);
        int u = room < 0 ? SKIP_SPACE : usage(p, faces->room[room].tag);
        bool outside_room = room < 0 || SAME(room_kind(app.lib, p, faces->room[room].tag), "exterior");
        if (light)
            slot = outside_room ? "lightPath" : "lightCeiling";
        else if (outside_room)
            return NULL;
        else if (u == GARAGE_SPACE && cmd == EL_OUTLET)
            return placed_free(&ctx, catalog("el-outlet-ceiling"), NULL, q, app.placement_angle, preview);
        else
            slot = "outletFloor";
        return placed_free(&ctx, electrical_slot(p, slot), slot, q, app.placement_angle, preview);
    }
    Json *cab = m.w ? counter_at(&ctx, m) : NULL;
    int u = m.w && m.room >= 0 ? usage(p, faces->room[m.room].tag) : GENERAL_SPACE;
    bool counter = cab && fixture_kind(cab) != SINK_UNIT;
    if (!specific) {
        if (sw)
            slot = m.exterior ? "switchExterior" : "switch";
        else if (light)
            slot = m.exterior ? "lightExterior" : "lightWall";
        else if (cmd == EL_220)
            slot = "outlet220";
        else if (m.exterior)
            slot = "outletExterior";
        else
            slot = counter || cmd == EL_GFCI || wet(u) ? "outletGfci" : "outlet110";
        item = electrical_slot(p, slot);
    }
    if (!item)
        return NULL;
    double h = num(item, "height") * .5,
           center = number(get(item, "electrical"), "center", num(item, "elevation") + h);
    double click = hit ? hit->elevation - num(level, "elevation") - room_offset(p, level, faces, q) : 0;
    if (m.cab) {
        double z = num(m.cab, "elevation"), lo = z + h + .5, hi = z + num(m.cab, "height") - h - .5;
        center = z + (use ? number(cfg, "cabinetSide", 32) : center);
        if (hit && fabs(click - center) > 8)
            center = click;
        center = hi < lo ? (hi + lo) * .5 : clamp(center, lo, hi);
    } else if (!specific && !light && use) {
        if (counter) {
            Cabinet c = cabinet(p, cab);
            center = c.z + c.height + c.thick + number(cfg, "aboveCabinet", 6);
        } else if (sw)
            center = number(cfg, "switchHeight", 48);
        else if (u == GARAGE_SPACE && cmd == EL_OUTLET)
            center = number(cfg, "garageHeight", 48);
        else
            center = number(cfg, "outletHeight", 14);
    }
    if (!m.cab && hit && fabs(click - center) > 8)
        center = fmax(h + .5, click);
    return placed_on(&ctx, item, slot, m, center, preview);
}
Json *device_at(Json *p, Json *level, const Faces *faces, V q, int cmd, Json *item, bool preview) {
    return place_device(p, level, faces, q, cmd, item, preview, NULL);
}

enum MarkType { GLAZING = -3, DOORWAY = -2, OBSTACLE = -1 };
typedef struct {
    double lo, hi, z;
    int kind;
    Json *source;
} Mark;
typedef struct {
    Json *wall;
    V a, u, n;
    double len;
    Mark *mark;
    int count, cap;
} Edge;
typedef struct {
    int edge;
    double lo, hi;
} Piece;
typedef struct {
    Piece *a;
    int n, cap;
} Pieces;
static void mark(Edge *e, double lo, double hi, double z, int kind, Json *source) {
    if (hi < 0 || lo > e->len || hi - lo < .01 || e->count >= 32768)
        return;
    if (e->count == e->cap) {
        e->cap = e->cap ? e->cap * 2 : 8;
        e->mark = resize(e->mark, (size_t)e->cap * sizeof(Mark));
    }
    e->mark[e->count++] = (Mark){lo, hi, z, kind, source};
}
static int by_start(const void *a, const void *b) {
    double d = ((const Mark *)a)->lo - ((const Mark *)b)->lo;
    return (d > 0) - (d < 0);
}
static void usable(Pieces *pieces, int index, double a, double b) {
    if (b - a <= .5 || pieces->n >= 65536)
        return;
    if (pieces->n == pieces->cap) {
        pieces->cap = pieces->cap ? 2 * pieces->cap : 16;
        pieces->a = resize(pieces->a, (size_t)pieces->cap * sizeof(Piece));
    }
    pieces->a[pieces->n++] = (Piece){index, a, b};
}
static Edge *edges_of(Context *ctx, Room r, Pieces *pieces) {
    if (!r.edges || r.n < 3)
        return NULL;
    Edge *edges = calloc((size_t)r.n, sizeof(Edge));
    if (!edges)
        return NULL;
    Json *ops = get(ctx->p, "openings"), *objects = get(ctx->p, "objects");
    int first = 0;
    for (int i = 1; i < r.n; i++) {
        double x = round(r.p[i].x * 100), y = round(r.p[first].x * 100);
        if (x < y || (x == y && r.p[i].y < r.p[first].y))
            first = i;
    }
    for (int k = 0; k < r.n; k++) {
        int i = (first + k) % r.n;
        Stretch span = ctx->faces->edge[r.edges[i] / 2];
        Edge *e = edges + k;
        V a = r.p[i], b = r.p[(i + 1) % r.n], u = unit(sub(b, a));
        e->a = a;
        e->len = dist(a, b);
        e->u = u;
        e->n = perp(u);
        e->wall = span.wall;
        if (!valid_host(e->wall) || e->len < .01)
            continue;
        double lo = dist(pt(e->wall, "a"), span.a), hi = dist(pt(e->wall, "a"), span.b);
        EACH (ops, j) {
            Json *o = at(ops, j);
            double off = num(o, "offset");
            if (!is(o, "wallId", id(e->wall)) || off < lo - .5 || off > hi + .5)
                continue;
            double center = dot(sub(along(e->wall, off), a), u), half = num(o, "width") * .5;
            int kind = !is(o, "kind", "window") ? DOORWAY : num(o, "sill") < 18 ? OBSTACLE : GLAZING;
            mark(e, center - half, center + half, num(o, "sill"), kind, o);
        }
        for (int j = 0; j < ctx->before; j++) {
            Json *o = at(objects, j);
            if (!is(o, "levelId", id(ctx->level)))
                continue;
            int kind = fixture_kind(o);
            if (!kind)
                continue;
            Cabinet c = cabinet(ctx->p, o);
            V d = sub(c.center, a);
            double offset = dot(d, e->n), s = dot(d, u), x = dot(c.u, e->n);
            if (fabs(x) >= .95) {
                V side = sub(d, mul(c.u, (x > 0 ? 1 : -1) * c.width * .5));
                double t = dot(side, e->n), mid = dot(side, u);
                if (t >= -1 && t <= 4)
                    mark(e, mid - c.depth * .5, mid + c.depth * .5, 0, OBSTACLE, o);
            }
            if (fabs(dot(c.u, u)) < .95 || dot(c.d, e->n) < .9 ||
                fabs(offset - dot(c.d, e->n) * c.depth * .5) > 4)
                continue;
            s -= dot(c.d, u) * c.depth * .5;
            double x0 = fmax(0, s - c.width * .5), x1 = fmin(e->len, s + c.width * .5);
            if (x1 - x0 >= 1)
                mark(e, x0, x1, c.z + c.height + c.thick, kind, o);
        }
        if (e->count > 1)
            qsort(e->mark, (size_t)e->count, sizeof(Mark), by_start);
        double start = 0;
        for (int j = 0; j < e->count; j++) {
            Mark m = e->mark[j];
            if (m.kind == GLAZING)
                continue;
            usable(pieces, k, start, fmin(m.lo, e->len));
            start = fmax(start, m.hi);
        }
        usable(pieces, k, start, e->len);
    }
    return edges;
}
static V position(Edge *e, double s) {
    return add(e->a, mul(e->u, s));
}
static void clear_glass(Edge *e, double *s, double *height, double lo, double hi) {
    for (int j = 0; j < e->count; j++) {
        Mark m = e->mark[j];
        if (m.kind != GLAZING || m.z >= *height + 3.5 || *s < m.lo - 3.5 || *s > m.hi + 3.5)
            continue;
        double a = m.lo - 4.5, b = m.hi + 4.5;
        if (a >= lo && a <= hi && (b > hi || fabs(a - *s) <= fabs(b - *s)))
            *s = a;
        else if (b <= hi && b >= lo)
            *s = b;
        else
            *height = fmax(8.5, m.z - 4.5);
    }
}
static bool existing(Context *ctx, V pos, V n, bool light) {
    Json *objs = get(ctx->p, "objects");
    int end = light ? count(objs) : ctx->before;
    for (int i = 0; i < end; i++) {
        Json *o = at(objs, i);
        if (!is(o, "levelId", id(ctx->level)))
            continue;
        if (light) {
            if (dist(xy(o), pos) < 18 && is(definition(app.lib, o), "mount", "ceiling") && has_lights(o))
                return true;
        } else if (is(device_meta(o), "kind", "outlet")) {
            V f = rotate(v(0, 1), num(o, "rotation"));
            if (dot(n, f) > .5 && dist(pos, sub(xy(o), mul(f, num(o, "depth") * .5))) < 24)
                return true;
        }
    }
    return false;
}
static Json *station(Context *ctx, Edge *e, double x, double height, const char *item) {
    V point0 = position(e, x);
    bool slot = strncmp(item, "el-", 3) != 0;
    Json *it = slot ? electrical_slot(ctx->p, item) : catalog(item);
    if (!it || (is(get(it, "electrical"), "kind", "outlet") && existing(ctx, point0, e->n, false)))
        return NULL;
    Mount m = {
        .point = point0, .n = e->n, .w = e->wall, .x = dot(sub(point0, pt(e->wall, "a")), unit(vec(e->wall)))};
    return placed_on(ctx, it, slot ? item : NULL, m, height, false);
}
static bool connected(Edge *edges, int n, Piece p, Piece q) {
    return p.hi >= edges[p.edge].len - .5 && q.lo <= .5 && q.edge == (p.edge + 1) % n;
}
static void counter_spots(Context *ctx, Edge *e, Mark run, int use) {
    double length0 = run.hi - run.lo;
    if (length0 < 12)
        return;
    int n = (int)clamp(ceil(length0 / 48 - 1e-9), 1, 1024);
    for (int i = 0; i < n; i++) {
        double x = run.lo + length0 * (i + .5) / n, h = run.z + number(ctx->cfg, "aboveCabinet", 6);
        for (int j = 0; j < e->count; j++) {
            Mark m = e->mark[j];
            if (m.kind != SINK_UNIT)
                continue;
            double sink = (m.lo + m.hi) * .5;
            if (fabs(x - sink) >= 12)
                continue;
            bool a = sink - 15 >= run.lo + 3, b = sink + 15 <= run.hi - 3;
            if (b && (x >= sink || !a))
                x = sink + 15;
            else if (a)
                x = sink - 15;
        }
        clear_glass(e, &x, &h, run.lo + 3, run.hi - 3);
        station(ctx, e, x, h, wet(use) || use == KITCHEN_SPACE ? "outletGfci" : "outlet110");
    }
}
static bool service_counter(Context *ctx, Room room, Edge *e, int use, Json **vanity, int *nlights) {
    bool any = false;
    Mark run = {0};
    bool active = false;
    for (int j = 0; j <= e->count; j++) {
        bool end = j == e->count;
        Mark m = end ? (Mark){0} : e->mark[j];
        if (!end && (m.kind == BASE_UNIT || m.kind == SINK_UNIT)) {
            if (!vanity && m.kind == SINK_UNIT) {
                V pos = add(position(e, (m.lo + m.hi) * .5), mul(e->n, num(m.source, "depth") * .5));
                if (inside(pos, room.p, room.n) && !existing(ctx, pos, v(0, 0), true))
                    placed_free(ctx, electrical_slot(ctx->p, "lightSink"), "lightSink", pos, 0, false);
            }
            if (active && m.lo <= run.hi + 3) {
                run.hi = fmax(m.hi, run.hi);
                run.z = fmax(m.z, run.z);
                continue;
            }
            if (!active) {
                active = true;
                run = m;
                continue;
            }
        } else if (!end) {
            if (!vanity && m.kind >= FRIDGE_UNIT && m.kind <= WASHER_UNIT) {
                const char *keys[] = {use == LAUNDRY_SPACE ? "outletGfci" : "outlet110", "outlet220",
                                      "el-outlet-dryer", "outletGfci"};
                double h[] = {44, 6, 30, 42};
                int idx = m.kind - FRIDGE_UNIT;
                station(ctx, e, (m.lo + m.hi) * .5, h[idx], keys[idx]);
            }
            continue;
        }
        if (active) {
            if (!vanity) {
                counter_spots(ctx, e, run, use);
                any |= run.hi - run.lo >= 12;
            } else if (run.hi - run.lo >= 18 && *nlights < 32) {
                Json *o = station(ctx, e, (run.lo + run.hi) * .5, 80, "el-light-vanity");
                if (o)
                    vanity[(*nlights)++] = o;
            }
        }
        run = m;
    }
    return any;
}
static void wall_outlets(Context *ctx, Room room, Edge *edges, Pieces pieces, int use) {
    if (use == PORCH_SPACE || use == CLOSET_SPACE || use == SKIP_SPACE)
        return;
    bool counter = false;
    for (int i = 0; i < room.n; i++)
        counter |= service_counter(ctx, room, edges + i, use, NULL, NULL);
    if (!pieces.n || (use == BATH_SPACE && counter))
        return;
    Bounds bounds0 = room_bounds(&room);
    V size = sub(bounds0.hi, bounds0.lo);
    if (use == HALL_SPACE && fmax(size.x, size.y) < 120)
        return;
    Piece *list = pieces.a;
    int n = pieces.n, first = 0;
    for (int i = 0; i < n; i++)
        if (!connected(edges, room.n, list[i], list[(i + 1) % n])) {
            first = (i + 1) % n;
            break;
        }
    bool one = use == HALL_SPACE || use == BATH_SPACE;
    int best = 0;
    double longest = 0;
    for (int pass = 0; pass < (one ? 2 : 1); pass++) {
        for (int i = 0; i < n;) {
            int start = i;
            double length0 = 0;
            do {
                Piece p = list[(first + i) % n];
                length0 += p.hi - p.lo;
                i++;
                if (i == n || !connected(edges, room.n, p, list[(first + i) % n]))
                    break;
            } while (i < n);
            if (one && !pass) {
                if (length0 > longest) {
                    longest = length0;
                    best = start;
                }
                continue;
            }
            if ((one && start != best) || length0 < (use == BATH_SPACE ? 12 : 24))
                continue;
            int count0 = one ? 1 : (int)clamp(ceil(length0 / 144 - 1e-9), 1, 2048);
            double at0 = 0;
            int j = start;
            for (int k = 0; k < count0; k++) {
                double d = length0 * (k + .5) / count0;
                Piece p = list[(first + j) % n];
                while (j + 1 < i && d > at0 + p.hi - p.lo + 1e-9) {
                    at0 += p.hi - p.lo;
                    j++;
                    p = list[(first + j) % n];
                }
                Edge *e = edges + p.edge;
                double lo = p.lo < .5 ? 6 : p.lo, hi = p.hi > e->len - .5 ? e->len - 6 : p.hi;
                double x = hi < lo ? (p.lo + p.hi) * .5 : clamp(p.lo + d - at0, lo, hi);
                double h = use == BATH_SPACE     ? 36 + number(ctx->cfg, "aboveCabinet", 6)
                           : use == GARAGE_SPACE ? number(ctx->cfg, "garageHeight", 48)
                                                 : number(ctx->cfg, "outletHeight", 14);
                clear_glass(e, &x, &h, p.lo + 3, p.hi - 3);
                station(ctx, e, x, h, wet(use) ? "outletGfci" : "outlet110");
            }
        }
    }
}

static double edge_distance(Room room, V q) {
    double result = INFINITY;
    for (int i = 0; i < room.n; i++)
        result = fmin(result, dist(q, closest(q, room.p[i], room.p[(i + 1) % room.n])));
    return result;
}
static V avoid_label(Context *ctx, Room r, V point0, double radius) {
    Json *spec = get(r.tag, "labelSpec"), *options = get(r.tag, "labelOptions");
    if (!r.tag || !visible(ctx->p, "room-labels", false) || !option(options, "show", true))
        return point0;
    V label = flag(spec, "absolute") ? xy(spec) : add(r.label, xy(spec));
    double size = number(spec, "size", number(get(settings(ctx->p), "roomLabels"), "size", 9));
    double w = size * fmax(4, strlen(room_name(app.lib, ctx->p, r.tag)) * .28), h = size * 1.4;
    if (fabs(point0.x - label.x) > w + radius || fabs(point0.y - label.y) > h + radius)
        return point0;
    V span = room_dimensions(&r);
    for (int i = 0; i < 4; i++) {
        V q = point0;
        double sign = (i & 1) ? -1 : 1;
        if ((span.x > span.y) == (i < 2))
            q.x = round(label.x + sign * (w + radius + 3));
        else
            q.y = round(label.y + sign * (h + radius + 3));
        if (inside(q, r.p, r.n) && edge_distance(r, q) >= radius + 12)
            return q;
    }
    return point0;
}
static int ceiling_lights(Context *ctx, Room r, int use, Json *loads[32]) {
    V spots[16];
    int n = 0;
    const char *key = "el-light-flush";
    if (use == KITCHEN_SPACE) {
        key = "el-light-recessed-6";
        Bounds b = room_bounds(&r);
        V size = sub(b.hi, b.lo);
        double spacing = clamp(ceiling_height(ctx, r.label) * .65, 48, 84);
        int nx = 1, ny = 1;
        for (int step = 0; step < 200; step++) {
            nx = (int)clamp(round(size.x / spacing), 1, 1000);
            ny = (int)clamp(round(size.y / spacing), 1, 1000);
            if (nx * ny <= 16)
                break;
            spacing *= 1.1;
        }
        for (int i = 0; i < nx && n < 16; i++)
            for (int j = 0; j < ny && n < 16; j++) {
                V q = v(round(b.lo.x + size.x * (i + .5) / nx), round(b.lo.y + size.y * (j + .5) / ny));
                if (inside(q, r.p, r.n) && edge_distance(r, q) >= 16)
                    spots[n++] = q;
            }
    } else if (use == DINING_SPACE)
        key = "el-light-chandelier";
    else if ((use == BED_SPACE && r.area >= 14400) || (use == LIVING_SPACE && r.area >= 21600))
        key = "el-fan-light";
    else if (use == GARAGE_SPACE)
        key = "el-light-panel";
    Json *it = catalog(key);
    if (!n)
        spots[n++] = v(round(r.label.x), round(r.label.y));
    double size = fmax(num(it, "width"), num(it, "depth"));
    if (n == 1 && size < 24)
        spots[0] = avoid_label(ctx, r, spots[0], size * .5 + 4);
    int placed = 0;
    for (int i = 0; i < n; i++) {
        Json *o = placed_free(ctx, it, NULL, spots[i], 0, false);
        if (o)
            loads[placed++] = o;
    }
    return placed;
}
static bool fits_switch(Edge *e, double x) {
    if (x < 4 || x > e->len - 4)
        return false;
    for (int i = 0; i < e->count; i++) {
        Mark m = e->mark[i];
        if (m.kind != GLAZING && x > m.lo - 3 && x < m.hi + 3)
            return false;
    }
    return true;
}
static void room_lights(Context *ctx, Room r, Edge *edges, int use) {
    Json *objects = get(ctx->p, "objects");
    bool sw = false;
    for (int i = 0; i < ctx->before; i++) {
        Json *o = at(objects, i);
        if (!is(o, "levelId", id(ctx->level)) || !inside(xy(o), r.p, r.n))
            continue;
        if (has_lights(o) && is(definition(app.lib, o), "mount", "ceiling"))
            return;
        if (is(device_meta(o), "kind", "switch"))
            sw = true;
    }
    Json *loads[32] = {0}, *switches[2] = {0};
    int n = ceiling_lights(ctx, r, use, loads), m = 0;
    if (use == BATH_SPACE)
        for (int i = 0; i < r.n; i++)
            service_counter(ctx, r, edges + i, use, loads, &n);
    if (!n || sw || !option(ctx->cfg, "autoSwitches", true) ||
        flag(get(ctx->p, "layerLocks"), "electrical-wiring"))
        return;
    Edge *side[2] = {0};
    Mark *door[2] = {0};
    double ranks[] = {-1, -1};
    for (int i = 0; i < r.n; i++) {
        Edge *e = edges + i;
        for (int j = 0; j < e->count; j++) {
            Mark *opening = e->mark + j;
            if (opening->kind != DOORWAY)
                continue;
            double rank = opening->hi - opening->lo + (is(opening->source, "kind", "door") ? 1e6 : 0);
            int k = rank > ranks[0] ? 0 : rank > ranks[1] ? 1 : 2;
            if (k == 2)
                continue;
            if (!k) {
                ranks[1] = ranks[0];
                door[1] = door[0];
                side[1] = side[0];
            }
            ranks[k] = rank;
            door[k] = opening;
            side[k] = e;
        }
    }
    for (int j = 0; j < 2; j++) {
        Edge *e = side[j];
        Mark *d = door[j];
        if (!d)
            continue;
        bool high = (dot(vec(e->wall), e->u) > 0) != flag(d->source, "hingeAtB");
        for (int k = 0; k < 2; k++) {
            double x = high ? d->hi + 6 : d->lo - 6;
            high = !high;
            if (!fits_switch(e, x))
                continue;
            Json *o = station(ctx, e, x, number(ctx->cfg, "switchHeight", 48), "switch");
            if (o) {
                switches[m++] = o;
                break;
            }
        }
    }
    if (!m)
        return;
    Json *last = switches[0];
    for (int i = 0; i < n; i++) {
        int best = i;
        double closest0 = INFINITY;
        for (int j = i; j < n; j++) {
            double d = dist(device_anchor(last), device_anchor(loads[j]));
            if (d < closest0) {
                best = j;
                closest0 = d;
            }
        }
        Json *next = loads[best];
        loads[best] = loads[i];
        loads[i] = next;
        connect_wire(ctx->p, last, next);
        last = next;
    }
    if (m == 2) {
        int best = 0;
        V pos = device_anchor(switches[1]);
        for (int j = 1; j < n; j++)
            if (dist(pos, device_anchor(loads[j])) < dist(pos, device_anchor(loads[best])))
                best = j;
        connect_wire(ctx->p, switches[1], loads[best]);
    }
}
static void outside(Context *ctx, int direction) {
    const Faces *f = ctx->faces;
    Json *ops = get(ctx->p, "openings"), *wall = NULL;
    double score = -INFINITY, lo = 0, hi = 0;
    V normal = {0}, best = {0};
    for (int i = 0; i < f->edges; i++) {
        Stretch e = f->edge[i];
        double len = dist(e.a, e.b);
        if ((e.left < 0) == (e.right < 0) || !valid_host(e.wall) || len < 36)
            continue;
        V n = mul(perp(unit(sub(e.b, e.a))), e.left < 0 ? 1 : -1);
        double facing = n.y * direction;
        if (facing < .5)
            continue;
        double start = dist(pt(e.wall, "a"), e.a), rank = len + facing * 100;
        EACH (ops, j) {
            Json *o = at(ops, j);
            if (is(o, "wallId", id(e.wall)) && is(o, "kind", "door") && num(o, "offset") >= start &&
                num(o, "offset") <= start + len) {
                rank += 2000;
                break;
            }
        }
        V mid = mul(add(e.a, e.b), .5);
        mid.x = floor(mid.x * 100 + .5);
        mid.y = floor(mid.y * 100 + .5);
        rank = -floor(-rank * 100 + .5);
        if (rank > score || (rank == score && (mid.x < best.x || (mid.x == best.x && mid.y < best.y)))) {
            best = mid;
            normal = n;
            score = rank;
            wall = e.wall;
            lo = start;
            hi = start + len;
        }
    }
    if (!wall)
        return;
    double length0 = hi - lo, margin = fmin(num(wall, "thickness") * .5 + 12, length0 * .5);
    double candidates[81];
    int n = 0, nd = 0;
    Json *doors[32];
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!is(o, "wallId", id(wall)) || !is(o, "kind", "door") || num(o, "offset") < lo ||
            num(o, "offset") > hi)
            continue;
        int j = nd;
        while (j && num(doors[j - 1], "width") < num(o, "width")) {
            if (j < COUNT(doors))
                doors[j] = doors[j - 1];
            j--;
        }
        if (j < COUNT(doors))
            doors[j] = o;
        if (nd < COUNT(doors))
            nd++;
    }
    for (int j = 0; j < nd; j++) {
        Json *o = doors[j];
        candidates[n++] = num(o, "offset") + num(o, "width") * .5 + 18;
        candidates[n++] = num(o, "offset") - num(o, "width") * .5 - 18;
    }
    for (int k = 0; k <= 16; k++)
        candidates[n++] = (lo + hi) * .5 + (k % 2 ? 1 : -1) * ((k + 1) / 2) * length0 / 18;
    for (int i = 0; i < n; i++) {
        double x = candidates[i];
        if (x < lo + margin || x > hi - margin)
            continue;
        bool blocked = false;
        EACH (ops, j) {
            Json *o = at(ops, j);
            if (is(o, "wallId", id(wall)) && (!is(o, "kind", "window") || num(o, "sill") < 20) &&
                fabs(x - num(o, "offset")) < num(o, "width") * .5 + 12) {
                blocked = true;
                break;
            }
        }
        if (blocked)
            continue;
        Edge e = {.wall = wall,
                  .a = add(pt(wall, "a"), mul(normal, num(wall, "thickness") * .5)),
                  .u = unit(vec(wall)),
                  .n = normal};
        station(ctx, &e, x, number(ctx->cfg, "outletHeight", 14), "outletExterior");
        break;
    }
}
int auto_devices(Json *p, Json *level, const Faces *faces, int room, bool lights, bool exterior) {
    if (!faces || !level)
        return 0;
    Context ctx = {p, level, get(settings(p), "electrical"), faces, count(get(p, "objects")), true};
    for (int i = 0; i < faces->n; i++) {
        Room r = faces->room[i];
        if ((room >= 0 && i != room) ||
            (room == -2 && !(faces == &app.faces ? room_selected(i) : selected(r.tag))) || room == -3)
            continue;
        if (count(get(p, "objects")) - ctx.before >= 4096)
            break;
        int use = usage(p, r.tag);
        if (use == SKIP_SPACE)
            continue;
        Pieces list = {0};
        Edge *e = edges_of(&ctx, r, &list);
        if (!e)
            continue;
        if (lights)
            room_lights(&ctx, r, e, use);
        else
            wall_outlets(&ctx, r, e, list, use);
        for (int j = 0; j < r.n; j++)
            free(e[j].mark);
        free(e);
        free(list.a);
    }
    if (!lights && exterior && level == site_floor(p)) {
        outside(&ctx, 1);
        outside(&ctx, -1);
    }
    return count(get(p, "objects")) - ctx.before;
}

Json *electrical_surface(Json *p, const PaintHit *hit, int cmd) {
    if (!hit || !hit->level || cmd < EL_OUTLET || cmd > EL_ADD_LIGHT)
        return NULL;
    Json *level = hit->level;
    bool ceiling = hit->normal.y < -.6, floor0 = hit->normal.y > .6;
    V q = hit->at, n = unit(v(hit->normal.x, hit->normal.z));
    if (ceiling || floor0) {
        Json *levels = get(p, "levels");
        double best = -INFINITY;
        EACH (levels, i) {
            Json *l = at(levels, i);
            double z = num(l, "elevation");
            if (z > best && z <= hit->elevation + (ceiling ? -1 : 1)) {
                best = z;
                level = l;
            }
        }
    }
    Faces f = detect(p, id(level));
    Context ctx = {p, level, get(settings(p), "electrical"), &f, 0};
    Json *o = NULL;
    if (cmd == EL_ADD_LIGHT) {
        q = add(q, mul(v(hit->normal.x, hit->normal.z), 12));
        o = placed_free(&ctx, catalog("el-added-light"), NULL, q, 0, false);
        if (o)
            setnum(o, "elevation",
                   fmax(0, hit->elevation + hit->normal.y * 12 - num(level, "elevation") -
                               room_offset(p, level, &f, q) - num(o, "height") * .5));
    } else if (ceiling || floor0) {
        const char *slot = NULL;
        Json *it = NULL;
        int ri = room_at(&f, q);
        bool inside_room = ri >= 0 && !SAME(room_kind(app.lib, p, f.room[ri].tag), "exterior");
        if (cmd == EL_LIGHT)
            slot = inside_room ? "lightCeiling" : "lightPath";
        else if (cmd == EL_OUTLET && ceiling)
            it = catalog("el-outlet-ceiling");
        else if (floor0 && inside_room && cmd != EL_SWITCH)
            slot = "outletFloor";
        if (slot)
            it = electrical_slot(p, slot);
        if (it)
            o = placed_free(&ctx, it, slot, q, 0, false);
    } else {
        q = add(q, mul(n, 2));
        o = place_device(p, level, &f, q, cmd, NULL, false, hit);
    }
    free_faces(&f);
    return o;
}
bool device_3d(int x, int y, bool walk_switch) {
    PaintHit hit;
    if (!view_surface(x, y, &hit))
        return false;
    if (walk_switch) {
        if (hit.distance > 150 || !is(device_meta(hit.owner), "kind", "switch"))
            return false;
        if (flip_switch(plan(), hit.owner))
            changed(true);
        else
            notice(L"Connect a light to this switch first.");
        return true;
    }
    Json *o = electrical_surface(plan(), &hit, app.variant);
    if (o) {
        select_one(o);
        changed(true);
    } else
        notice(L"This device does not fit on that surface.");
    return true;
}
