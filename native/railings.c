#include "desktop.h"

#define RAIL_STYLES "balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable"
#define STRINGERS "closed=Closed|open=Open|center=Center"

static const char *rail_style(Json *owner) {
    const char *s = text(owner, "railStyle");
    if (!*s)
        s = text(get(owner, "railing"), "style");
    if (!*s)
        s = text(owner, "railingStyle");
    return *s ? s : "balusters";
}
double rail_post_width(Json *o) {
    double base = is(o, "kind", "railing")  ? clamp(number(o, "thickness", 3.5), 2.5, 5.5)
                  : is(o, "type", "spiral") ? 2
                                            : 3.5;
    return clamp(number(o, "newelWidth", base), .5, 24);
}
static int run_order(const void *lhs, const void *rhs) {
    double a = ((const Range1 *)lhs)->lo, b = ((const Range1 *)rhs)->lo;
    return (a > b) - (a < b);
}
static int merge_spans(Range1 *q, int n) {
    qsort(q, (size_t)n, sizeof(*q), run_order);
    int m = 0;
    for (int i = 0; i < n; i++) {
        if (m && q[i].lo <= q[m - 1].hi + .5)
            q[m - 1].hi = fmax(q[m - 1].hi, q[i].hi);
        else
            q[m++] = q[i];
    }
    return m;
}
static bool covers(V a, V b, V x, V y, double reach, double padding, Range1 *out) {
    V u = unit(sub(b, a));
    if (fabs(cross(unit(sub(y, x)), u)) > .05 || fabs(cross(sub(x, a), u)) > reach ||
        fabs(cross(sub(y, a), u)) > reach)
        return false;
    double s = dot(sub(x, a), u), t = dot(sub(y, a), u);
    *out = (Range1){fmax(0, fmin(s, t) - padding), fmin(dist(a, b), fmax(s, t) + padding)};
    return out->hi - out->lo > .01;
}
static bool guarding_wall(Json *w, const char *level) {
    return is(w, "levelId", level) && num(w, "thickness") >= 2.5 && !is(w, "kind", "divider") &&
           !is(w, "kind", "slab-footing");
}
static int wall_covers(Json *p, const char *level, V a, V b, Range1 *cuts, int cap, V outward) {
    Json *walls = get(p, "walls");
    int n = 0;
    V dir = unit(sub(b, a));
    bool well = length(outward) < 1e-6;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!guarding_wall(w, level) || n >= cap)
            continue;
        double h = num(w, "thickness") * .5;
        if (well) {
            if (covers(a, b, pt(w, "a"), pt(w, "b"), h + 2, h, cuts + n))
                n++;
            continue;
        }
        V x = pt(w, "a"), y = pt(w, "b");
        if (dist(x, y) < 1e-6 || fabs(cross(unit(sub(y, x)), dir)) > .02 ||
            fabs(dot(sub(x, a), outward) - h) > 2)
            continue;
        double u = dot(sub(x, a), dir), v0 = dot(sub(y, a), dir);
        Range1 r = {fmax(0, fmin(u, v0)), fmin(dist(a, b), fmax(u, v0))};
        if (r.hi - r.lo > .5)
            cuts[n++] = r;
    }
    return n;
}
typedef struct {
    V a, b;
    double height;
} Arrival;
typedef struct {
    Arrival e[12];
    int n;
    V center;
    double size, rotation;
} Doors;
static void spiral_exits(void *ctx, const Tread *t) {
    Doors *doors = ctx;
    if (!t->landing)
        return;
    for (int i = 0; i < t->count && doors->n < COUNT(doors->e) - 1; i++) {
        V a = t->points[i], b = t->points[(i + 1) % t->count];
        V u = rotate(sub(a, doors->center), -doors->rotation);
        V v0 = rotate(sub(b, doors->center), -doors->rotation);
        if ((fabs(u.x - v0.x) < 1e-6 && fabs(fabs(u.x) - doors->size) < 1e-6) ||
            (fabs(u.y - v0.y) < 1e-6 && fabs(fabs(u.y) - doors->size) < 1e-6))
            doors->e[doors->n++] = (Arrival){a, b, t->top};
    }
}
static Doors passages(Json *p, Json *o) {
    bool spiral = is(o, "type", "spiral");
    Doors d = {.center = xy(o), .size = spiral_well_half(o), .rotation = num(o, "rotation")};
    StairLayout l = stair_layout(p, o, spiral ? spiral_exits : NULL, &d);
    if (!spiral)
        d.e[d.n++] = (Arrival){l.top[0], l.top[1], l.base + l.rise};
    d.e[d.n++] = (Arrival){l.bottom[0], l.bottom[1], l.base};
    return d;
}
static int arrival_cuts(Json *p, V a, V b, double z, double reach, double pad, Range1 *cuts, int cap,
                        bool guards) {
    int n = 0;
    Json *stairs = get(p, "stairs");
    EACH (stairs, i) {
        Json *o = at(stairs, i);
        if (is(o, "type", "landing") || (!guards && !option(o, "railOpenings", true)))
            continue;
        Doors d = passages(p, o);
        for (int k = 0; k < d.n && n < cap; k++) {
            Arrival door = d.e[k];
            if (fabs(door.height - z) > 1.5)
                continue;
            if (covers(a, b, door.a, door.b, reach, pad, cuts + n) && (guards || cuts[n].hi - cuts[n].lo >= 6))
                n++;
        }
    }
    return n;
}
int rail_gaps(Json *p, Json *w, Range1 *out, int cap) {
    Json *level = find_id(get(p, "levels"), text(w, "levelId"));
    if (!level || !out || cap <= 0 || length(vec(w)) < 6)
        return 0;
    int n = arrival_cuts(p, pt(w, "a"), pt(w, "b"), num(level, "elevation"), num(w, "thickness") * .5 + 3, 0,
                         out, cap, false);
    return merge_spans(out, n);
}

void rail_add(RailList *list, RailRun r) {
    double len = dist(r.a, r.b);
    if (len < .05 || list->n >= 8192)
        return;
    if (list->n == list->cap) {
        list->cap = list->cap ? list->cap * 2 : 16;
        list->runs = resize(list->runs, sizeof(RailRun) * (size_t)list->cap);
    }
    if (!r.style)
        r.style = rail_style(r.owner);
    double spacing = number(r.owner, "newelSpacing", 72),
           pitch = clamp(number(r.owner, "balusterSpacing", 4), 1, 72);
    if (r.wall || !option(r.owner, "newels", true))
        r.start = r.end = false;
    if (r.start || r.end) {
        if (r.start)
            for (int i = list->n - 1; i >= 0; i--) {
                RailRun t = list->runs[i];
                if (t.owner != r.owner)
                    break;
                if ((t.end && dist(t.b, r.a) < .01 && fabs(t.zb - r.za) < .01) ||
                    (t.start && dist(t.a, r.a) < .01 && fabs(t.za - r.za) < .01)) {
                    r.start = false;
                    break;
                }
            }
        r.posts = spacing > 0 && r.step < .001 ? (int)clamp(ceil(len / spacing - 1e-9) - 1, 0, 1024) : 0;
    }
    if (!r.wall && (SAME(r.style, "balusters") || SAME(r.style, "metal"))) {
        if (r.step > .001)
            r.pickets = (int)clamp(round(fabs(r.zb - r.za) / r.step * number(r.owner, "balustersPerTread", 2)),
                                   1, 4096);
        else
            r.pickets = (int)clamp(ceil(len / pitch - 1e-9) - 1, 0, 4096);
    }
    list->runs[list->n++] = r;
}
static void rails_below(Json *p, int index, bool openings, RailList *rails) {
    Json *stairs = get(p, "stairs"), *lower = at(get(p, "levels"), index - 1);
    if (!lower)
        return;
    EACH (stairs, i) {
        Json *s = at(stairs, i);
        if (is(s, "type", "landing"))
            continue;
        if (openings ? through_floor(p, s, index) : is(s, "levelId", id(lower)))
            stair_rails(p, s, rails);
    }
}
static double rail_top_at(RailRun r, V q) {
    V d = sub(r.b, r.a);
    double t = clamp(dot(sub(q, r.a), d) / fmax(1e-6, dot(d, d)), 0, 1);
    return r.za + (r.zb - r.za) * t + r.height;
}
/* A loft guard above a stair follows the handrail. Keep the upper rail level
   and shorten the infill where the flight rises above the loft floor. */
static void follow_flight(RailRun *r, const RailList *lower, double offset) {
    double len = dist(r->a, r->b), best = 1;
    V u = unit(sub(r->b, r->a));
    for (int i = 0; i < lower->n; i++) {
        RailRun f = lower->runs[i];
        if (f.wall || fabs(cross(unit(sub(f.b, f.a)), u)) > .02)
            continue;
        double distance = fabs(cross(sub(f.a, r->a), u));
        if (fabs(distance - offset) > .8 + fabs(num(f.owner, "railOffset")))
            continue;
        double x = dot(sub(f.a, r->a), u), y = dot(sub(f.b, r->a), u);
        double span = fmin(len, fmax(x, y)) - fmax(0, fmin(x, y));
        if (span <= best || span < len * .45)
            continue;
        best = span;
        r->lower_a = rail_top_at(f, r->a);
        r->lower_b = rail_top_at(f, r->b);
        r->follows = fmax(r->lower_a, r->lower_b) > r->za;
    }
    if (r->follows) {
        if (r->lower_a >= r->za + 1)
            r->start = false;
        if (r->lower_b >= r->zb + 1)
            r->end = false;
    }
}
static bool owns_newel(Json *walls, Json *w, V q) {
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (o == w || !is(o, "kind", "railing") || !is(o, "levelId", text(w, "levelId")) ||
            strcmp(id(o), id(w)) >= 0 || !option(o, "newels", true) || SAME(rail_style(o), "solid"))
            continue;
        if (dist(q, closest(q, pt(o, "a"), pt(o, "b"))) < .05)
            return false;
    }
    return true;
}

void railing_runs(Json *p, Json *w, RailList *out) {
    Json *level = find_id(get(p, "levels"), text(w, "levelId"));
    RailList lower = {0};
    EACH (get(p, "levels"), i)
        if (level == at(get(p, "levels"), i))
            rails_below(p, i, false, &lower);
    double z = num(level, "elevation");
    Range1 gaps[256];
    int n = rail_gaps(p, w, gaps, COUNT(gaps));
    double len = length(vec(w)), lo = 0;
    Json *walls = get(p, "walls");
    double cuts[514];
    int k = 0;
    cuts[k++] = 0;
    cuts[k++] = len;
    EACH (walls, i) {
        Json *other = at(walls, i);
        if (other == w || !is(other, "levelId", id(level)))
            continue;
        for (int j = 0; j < 2; j++) {
            V point0 = pt(other, j ? "b" : "a");
            double x = dot(sub(point0, pt(w, "a")), unit(vec(w)));
            if (x > 1 && x < len - 1 && dist(point0, along(w, x)) < .05 && k < COUNT(cuts))
                cuts[k++] = x;
        }
    }
    for (int i = 1; i < k; i++) {
        double x = cuts[i];
        int j = i;
        while (j > 0 && x < cuts[j - 1]) {
            cuts[j] = cuts[j - 1];
            j--;
        }
        cuts[j] = x;
    }
    for (int i = 0; i <= n; i++) {
        double hi = i < n ? gaps[i].lo : len;
        for (int t = 1; t < k; t++) {
            double a = fmax(lo, cuts[t - 1]), b = fmin(hi, cuts[t]);
            if (b - a < .01)
                continue;
            RailRun run0 = {.a = along(w, a),
                            .b = along(w, b),
                            .za = z,
                            .zb = z,
                            .height = number(w, "height", 36),
                            .owner = w,
                            .start = true,
                            .end = true};
            int prev = out->n;
            rail_add(out, run0);
            if (prev < out->n) {
                RailRun *part = out->runs + prev;
                if (part->start && !owns_newel(walls, w, part->a))
                    part->start = false;
                if (part->end && !owns_newel(walls, w, part->b))
                    part->end = false;
                follow_flight(part, &lower, num(w, "thickness") * .5 + 1.75);
            }
        }
        if (i < n)
            lo = gaps[i].hi;
    }
    free(lower.runs);
}
typedef struct {
    Json *p, *o;
    RailList *out;
    int landings;
    V start[2];
    double z0;
} StairSides;
static void rail_section(StairSides *sides, V a, V b, V inward, double za, double zb, double step, int side,
                         const char *section, bool first, bool last) {
    double len = dist(a, b);
    if (len < .1)
        return;
    Json *o = sides->o, *p = sides->p;
    bool landing = side < 0;
    char key[64];
    snprintf(key, sizeof key, "%s%s", landing ? "" : side ? "right:" : "left:", section);
    const char *mode = text(get(o, "railEdges"), key);
    bool force = SAME(mode, "on"),
         wall = !landing && fabs(zb - za) > .01 && flag(o, side ? "wallRailRight" : "wallRailLeft");
    bool enabled = landing ? (flag(o, "railLeft") || flag(o, "railRight"))
                           : option(o, side ? "railRight" : "railLeft", true);
    if (SAME(mode, "off"))
        enabled = false;
    if (!force && !enabled && !wall)
        return;
    Range1 cuts[256];
    int n = 0;
    if (!force) {
        n = wall_covers(p, text(o, "levelId"), a, b, cuts, COUNT(cuts), mul(unit(inward), -1));
        if (landing)
            n += arrival_cuts(p, a, b, za, 3, 0, cuts + n, COUNT(cuts) - n, true);
        n = merge_spans(cuts, n);
    }
    V dir = unit(sub(b, a));
    for (int i = 0; i <= n; i++) {
        for (int cover = 0; cover < 2; cover++) {
            if (cover ? (!wall || i == n) : (!enabled && !force))
                continue;
            double lo = cover ? cuts[i].lo
                        : i   ? cuts[i - 1].hi
                              : 0,
                   hi = cover   ? cuts[i].hi
                        : i < n ? cuts[i].lo
                                : len;
            if (hi - lo < .1 || (!force && (cover || n) && hi - lo < 6))
                continue;
            double offset = cover ? 2.75 : 1.75 + num(o, "railOffset");
            V origin = add(a, mul(unit(inward), offset));
            RailRun part = {.a = add(origin, mul(dir, lo)),
                            .b = add(origin, mul(dir, hi)),
                            .za = za + (zb - za) * lo / len,
                            .zb = za + (zb - za) * hi / len,
                            .step = step,
                            .height = number(o, fabs(za - zb) < .01 ? "landingRailHeight" : "railHeight", 36),
                            .owner = o,
                            .start = first || lo > .01,
                            .end = last || hi < len - .01,
                            .wall = cover != 0};
            rail_add(sides->out, part);
        }
    }
}

static void stair_sides(void *ctx, const Tread *t) {
    StairSides *st = ctx;
    Json *o = st->o;
    bool left = is(o, "turn", "left");
    V *q = t->points;
    if (t->landing) {
        if (is(o, "type", "spiral"))
            return;
        if (is(o, "type", "landing")) {
            for (int i = 0; i < 4; i++) {
                V a = q[i], b = q[(i + 1) % 4];
                char name[32];
                snprintf(name, sizeof name, "edge:%d", i);
                rail_section(st, a, b, sub(xy(o), mul(add(a, b), .5)), t->top, t->top, 0, -1, name, true, true);
            }
            return;
        }
        bool u = is(o, "type", "u"), split = u && flag(o, "splitLanding");
        bool second = st->landings++ > 0;
        V across = unit(sub(q[1], q[0])), up = unit(sub(q[3], q[0]));
        double z = t->top, gap = number(o, "gap", 4), width = num(o, "width");
        int side = left ? 1 : 0;
        if (!second)
            rail_section(st, q[0], q[3], across, z, z, 0, side, "land-side", true, true);
        rail_section(st, q[3], q[2], mul(up, -1), z, z, 0, side, "land-back", true, true);
        if (!u)
            return;
        if (!split || second)
            rail_section(st, q[2], q[1], mul(across, -1), z, z, 0, side, "land-far", true, true);
        if (gap > .5) {
            V start = second ? q[0] : add(q[0], mul(across, width));
            rail_section(st, start, add(start, mul(across, split ? gap * .5 : gap)), up, z, z, 0, 1 - side,
                         "gap", true, true);
        }
        return;
    }
    if (t->flight || t->ramp) {
        if (t->first_step || t->ramp) {
            st->start[0] = t->front[0];
            st->start[1] = t->front[1];
            st->z0 = t->top - (t->ramp ? t->step : 0);
        }
        if (!t->last_step && !t->ramp)
            return;
        for (int side = 0; side < 2; side++)
            rail_section(st, st->start[side], t->back[side], sub(t->front[1 - side], t->front[side]), st->z0,
                         t->top + (t->ramp ? 0 : t->step), t->ramp ? 0 : t->step, side,
                         t->flight == 2 ? "f2" : "f1", true, true);
        return;
    }
    if (is(o, "type", "winder")) {
        V pivot = q[0];
        double step = t->step / (t->count - 2);
        for (int i = 1; i < t->count - 1; i++) {
            V a = q[i], b = q[i + 1], inward = perp(unit(sub(b, a)));
            if (dot(inward, sub(pivot, a)) < 0)
                inward = mul(inward, -1);
            rail_section(st, a, b, inward, t->top + (i - 1) * step, t->top + i * step, t->step, left ? 1 : 0,
                         "winders", i == 1, i == t->count - 2);
        }
        return;
    }
    for (int i = 0; i < 2; i++) {
        if (is(o, "type", "spiral") && i != (left ? 1 : 0))
            continue;
        V a = t->front[i], b = t->back[i], mid = mul(add(a, b), .5);
        V inside0 = sub(xy(o), mid);
        if (i != (left ? 1 : 0))
            inside0 = mul(inside0, -1);
        rail_section(st, a, b, inside0, t->top, t->top + t->step, t->step, i, "arc", t->index == 0, t->last);
    }
}
void stair_rails(Json *p, Json *o, RailList *out) {
    StairSides sides = {p, o, out};
    stair_layout(p, o, stair_sides, &sides);
}
static bool floor_there(Json *p, const Faces *f, V test) {
    if (!f)
        return true;
    int i = room_at(f, test);
    return i >= 0 && !SAME(room_kind(app.lib, p, f->room[i].tag), "open-below");
}
static Json *guard_owner(Json *p, Json *sources, Json *ring) {
    Json *stairs = get(p, "stairs"), *owner = NULL;
    double best = 0, area = 0, nearest = INFINITY;
    int previous = -1;
    V q = xy(at(ring, 0));
    EACH (sources, i) {
        Json *item = at(sources, i);
        int k = (int)num(item, "index");
        if (previous != k)
            area = 0;
        previous = k;
        double d = dist(q, xy(item));
        if (!best && d < nearest) {
            nearest = d;
            owner = at(stairs, k);
        }
        if (!in_outline(ring, xy(item)))
            continue;
        area += num(item, "area");
        if (area > best) {
            best = area;
            owner = at(stairs, k);
        }
    }
    return owner;
}
static double floor_limit(Json *p, const Faces *f, V start, V axis, double yes, double no) {
    for (int i = 0; i < 28; i++) {
        double mid = (yes + no) * .5;
        if (floor_there(p, f, add(start, mul(axis, mid))))
            yes = mid;
        else
            no = mid;
    }
    return yes;
}
static void guard_spans(Json *p, Json *o, const Faces *floor0, const RailList *lower, RailList *out, V a,
                        V axis, V normal, double len, double lo, double hi, V start, V end, double z) {
    if (hi - lo < 2)
        return;
    int steps = floor0 ? (int)clamp(ceil((hi - lo) / 2), 1, 8192) : 1, first = -1;
    for (int i = 0; i <= steps; i++) {
        V mid = add(a, mul(axis, lo + (hi - lo) * (i + .5) / steps));
        if (i < steps && floor_there(p, floor0, sub(mid, mul(normal, 4)))) {
            if (first < 0)
                first = i;
            continue;
        }
        if (first < 0)
            continue;
        double left = lo + (hi - lo) * first / steps, right = lo + (hi - lo) * i / steps;
        double radius = (hi - lo) / steps * .5;
        V outside = sub(a, mul(normal, 4));
        if (first)
            left = floor_limit(p, floor0, outside, axis, left + radius, left - radius);
        if (i < steps)
            right = floor_limit(p, floor0, outside, axis, right - radius, right + radius);
        first = -1;
        if (right - left < 2)
            continue;
        V x = left < .01 ? start : add(add(a, mul(axis, left)), mul(normal, 1.75));
        V y = right > len - .01 ? end : add(add(a, mul(axis, right)), mul(normal, 1.75));
        RailRun r = {.a = x,
                     .b = y,
                     .za = z,
                     .zb = z,
                     .height = number(o, "landingRailHeight", number(o, "railHeight", 36)),
                     .owner = o,
                     .guard = true,
                     .start = true,
                     .end = true};
        follow_flight(&r, lower, 0);
        rail_add(out, r);
    }
}
void well_guards(Json *p, int index, const Faces *floor0, RailList *out) {
    Json *level = at(get(p, "levels"), index), *sources = node(ARRAY),
         *open = stair_outlines(p, index, sources);
    double z = num(level, "elevation");
    RailList lower = {0};
    if (count(open))
        rails_below(p, index, true, &lower);
    EACH (open, i) {
        Json *ring = at(open, i);
        int m = count(ring);
        if (m < 3 || m > 4096)
            continue;
        Json *o = guard_owner(p, sources, ring);
        if (!o)
            continue;
        double sign = polygon_signed_area(ring) < 0 ? -1 : 1;
        V *q = resize(NULL, sizeof(V) * (size_t)m), *inner = resize(NULL, sizeof(V) * (size_t)m);
        EACH (ring, j)
            q[j] = xy(at(ring, j));
        bool inset = offset_ring(q, m, 1.75, inner);
        int first = out->n;
        EACH (ring, j) {
            int next = (j + 1) % m;
            V a = q[j], b = q[next], axis = unit(sub(b, a)), normal = mul(perp(axis), sign);
            double len = dist(a, b);
            if (len < 2)
                continue;
            Range1 cuts[256];
            int n = wall_covers(p, id(level), a, b, cuts, COUNT(cuts), v(0, 0));
            n += arrival_cuts(p, a, b, z, 1, .5, cuts + n, COUNT(cuts) - n, true);
            n = merge_spans(cuts, n);
            V x = inset && dist(inner[j], a) < 6 ? inner[j] : add(a, mul(normal, 1.75));
            V y = inset && dist(inner[next], b) < 6 ? inner[next] : add(b, mul(normal, 1.75));
            for (int k = 0; k <= n; k++) {
                double lo = k ? cuts[k - 1].hi : 0, hi = k < n ? cuts[k].lo : len;
                guard_spans(p, o, floor0, &lower, out, a, axis, normal, len, lo, hi, x, y, z);
            }
        }
        if (out->n > first + 1 && out->runs[first].start &&
            dist(out->runs[first].a, out->runs[out->n - 1].b) < .01)
            out->runs[out->n - 1].end = false;
        free(inner);
        free(q);
    }
    free(lower.runs);
    drop(sources);
    drop(open);
}
Json *railing_options(void) {
    WallPreset *preset = wall_preset(HALF_WALL, DRAW_RAILING);
    Json *cfg = get(settings(plan()), "stairs"), *o = node(OBJECT);
    setnum(o, "height", drawing_height(HALF_WALL, DRAW_RAILING));
    setnum(o, "thickness", drawing_width(HALF_WALL, DRAW_RAILING));
    setstr(o, "railStyle", *preset->style ? preset->style : rail_style(cfg));
    return o;
}
void edit_railing_preset(bool reset) {
    WallPreset *preset = wall_preset(HALF_WALL, DRAW_RAILING);
    if (reset)
        *preset = (WallPreset){0};
    else {
        Json *o = railing_options();
        const Setting f[] = {{L"New railing", "railStyle", L"Style", CHOICE, 0, 0, 0, RAIL_STYLES},
                             {L"New railing", "height", L"Height", POSITIVE, 36, 24, 72},
                             {L"New railing", "thickness", L"Thickness", POSITIVE, 3.5, 1.5, 8}};
        Inspector ui = {L"New Railings", o, f, COUNT(f)};
        if (inspect_settings(&ui)) {
            preset->width = num(o, "thickness");
            preset->height = num(o, "height");
            snprintf(preset->style, sizeof preset->style, "%s", text(o, "railStyle"));
        }
        drop(o);
    }
    update_ui();
    redraw();
}

Json *draw_railing(Json *p, Json *level, V a, V b, bool deck) {
    Json *s = get(settings(p), "stairs"), *opts = node(OBJECT);
    setnum(opts, "height", number(s, "railHeight", 36));
    setstr(opts, "railStyle", *text(s, "railStyle") ? text(s, "railStyle") : "balusters");
    if (deck) {
        unset(opts, "railStyle");
        setnum(opts, "height", 36);
        ensure(opts, "deckRail", OBJECT);
    }
    bool drawing = p == plan() && app.variant == (deck ? DECK_RAIL : DRAW_RAILING);
    if (drawing)
        setnum(opts, "height", drawing_height(app.tool, app.variant));
    if (drawing && !deck) {
        WallPreset *preset = wall_preset(app.tool, app.variant);
        if (preset && *preset->style)
            setstr(opts, "railStyle", preset->style);
    }
    Json *o = wall_with(p, id(level), a, b, drawing ? drawing_width(app.tool, app.variant) : 3.5,
                        deck ? "deck-railing" : "railing", opts);
    drop(opts);
    return o;
}
bool stair_draw(V a, V b) {
    if (app.variant != DRAW_RAILING)
        return false;
    Json *w = draw_railing(plan(), floor_data(), a, b, false);
    if (w) {
        select_one(w);
        changed(true);
    }
    return true;
}

typedef struct {
    V p, dir;
    int kind;
} WellEdge;
static bool outline_stairwell(Json *p, Json *o, Json *level, Json *ring, StairLayout layout) {
    int n = count(ring);
    if (n < 3 || n > 512)
        return false;
    V *q = resize(NULL, (size_t)n * sizeof(V));
    WellEdge *edges = resize(NULL, (size_t)n * sizeof(WellEdge));
    Json *walls = get(p, "walls"), *tags = get(p, "roomTags");
    int wall_count = count(walls);
    bool attached = false;
    double area = polygon_signed_area(ring);
    for (int i = 0; i < n; i++)
        q[i] = xy(at(ring, area < 0 ? n - 1 - i : i));
    Doors doors = passages(p, o);
    for (int i = 0; i < n; i++) {
        V a = q[i], b = q[(i + 1) % n], u = unit(sub(b, a)), out = mul(perp(u), -1);
        double len = dist(a, b);
        edges[i] = (WellEdge){add(a, mul(out, 1.75)), u, 1};
        Range1 span;
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (!is(w, "levelId", id(level)) || is(w, "kind", "slab-footing") || is(w, "kind", "divider") ||
                flag(w, "noRoomDef"))
                continue;
            if (covers(a, b, pt(w, "a"), pt(w, "b"), num(w, "thickness") * .5 + 2, 1, &span) &&
                span.hi - span.lo > len * .8) {
                edges[i].p = add(a, mul(out, dot(sub(pt(w, "a"), a), out)));
                edges[i].kind = 0;
                attached = true;
                break;
            }
        }
        if (edges[i].kind && layout.reaches_above) {
            for (int j = 0; j < doors.n - 1; j++) {
                Arrival door = doors.e[j];
                if (covers(a, b, door.a, door.b, 1, .5, &span) && span.hi - span.lo >= len * .49) {
                    edges[i].kind = 2;
                    edges[i].p = a;
                    break;
                }
            }
        }
    }
    for (int i = 0; i < n; i++) {
        WellEdge prev = edges[(i + n - 1) % n], cur = edges[i];
        double det = cross(prev.dir, cur.dir);
        V corner =
            fabs(det) < 1e-9 ? cur.p : add(prev.p, mul(prev.dir, cross(sub(cur.p, prev.p), cur.dir) / det));
        if (dist(corner, q[i]) > 48)
            corner = cur.p;
        q[i] = corner;
    }
    Faces before = detect(p, id(level));
    for (int i = 0; i < n; i++) {
        V a = q[i], b = q[(i + 1) % n];
        if (!edges[i].kind || dist(a, b) < 1)
            continue;
        Json *w = NULL;
        if (edges[i].kind == 2)
            w = wall_add(p, id(level), a, b, 2, "divider");
        else {
            w = draw_railing(p, level, a, b, false);
            if (w) {
                setstr(w, "railStyle", rail_style(o));
                setnum(w, "height", number(o, "landingRailHeight", 36));
            }
        }
        if (w)
            setstr(w, "stairwellOf", id(o));
    }
    if (!attached) {
        V from = {0}, to = {0};
        double nearest = INFINITY;
        for (int i = 0; i < n; i++) {
            for (int j = 0; j < wall_count && j < count(walls); j++) {
                Json *w = at(walls, j);
                if (!is(w, "levelId", id(level)) || flag(w, "noRoomDef") || get(w, "stairwellOf"))
                    continue;
                V a = q[i], b = closest(a, pt(w, "a"), pt(w, "b"));
                double d = dist(a, b);
                if (d < .5)
                    attached = true;
                else if (d < nearest && d >= 1 && !inside(add(a, unit(sub(b, a))), q, n)) {
                    nearest = d;
                    from = a;
                    to = b;
                }
            }
        }
        if (!attached && isfinite(nearest)) {
            Json *w = wall_add(p, id(level), from, to, 2, "divider");
            if (w)
                setstr(w, "stairwellOf", id(o));
        }
    }
    Faces after = detect(p, id(level));
    int target = -1;
    for (int i = 0; i < after.n; i++) {
        Room r = after.room[i];
        if (inside(r.label, q, n) && r.area < fabs(area) * 1.5 &&
            (target < 0 || after.room[target].area < r.area))
            target = i;
    }
    if (target >= 0) {
        Json *tag = NULL;
        EACH (tags, i) {
            Json *t = at(tags, i);
            V point0 = pt(t, "at");
            if (!is(t, "levelId", id(level)) || !inside(point0, q, n))
                continue;
            int old = room_at(&before, point0);
            if (!tag && (old < 0 || before.room[old].area <= fabs(area) * 1.5)) {
                tag = t;
                continue;
            }
            int dest = -1;
            if (old >= 0)
                for (int j = 0; j < after.n; j++) {
                    V c = after.room[j].label;
                    if (!inside(c, q, n) && inside(c, before.room[old].p, before.room[old].n) &&
                        (dest < 0 || after.room[j].area > after.room[dest].area))
                        dest = j;
                }
            if (dest >= 0)
                setpt(t, "at", after.room[dest].label);
        }
        if (!tag)
            tag = create(p, "roomTags", id(level));
        setpt(tag, "at", after.room[target].label);
        setstr(tag, "name", "Stairwell");
        setstr(tag, "type", "open-below");
        setstr(tag, "stairwellOf", id(o));
        setbool(o, "autoStairwell", false);
        if (layout.bottom_landing)
            setbool(layout.bottom_landing, "autoStairwell", false);
        if (layout.top_landing)
            setbool(layout.top_landing, "autoStairwell", false);
    }
    free_faces(&before);
    free_faces(&after);
    free(q);
    free(edges);
    return target >= 0;
}
bool needs_stairwell(Json *p, Json *o, StairLayout l) {
    if (!o || !l.upper || flag(o, "down") || is(o, "type", "landing") || is(o, "type", "ramp") ||
        !option(o, "autoStairwell", true) || item_locked(o))
        return false;
    Json *rings = stair_well(p, o, l.upper);
    bool needed = count(rings) > 0;
    drop(rings);
    return needed;
}
bool create_stairwell(Json *p, Json *o) {
    if (!o || flag(o, "down") || is(o, "type", "landing") || is(o, "type", "ramp"))
        return false;
    StairLayout l = stair_layout(p, o, NULL, NULL);
    if (!l.upper)
        return false;
    Json *rings = stair_well(p, o, l.upper);
    Json *land[] = {l.bottom_landing, l.top_landing};
    for (int i = 0; i < 2; i++) {
        if (!land[i])
            continue;
        Json *other = stair_well(p, land[i], l.upper);
        EACH (other, j)
            push(rings, copy(at(other, j)));
        drop(other);
    }
    Json *merged = shape_boolean(rings, NULL, SHAPE_UNION), *big = NULL;
    double area = 0;
    EACH (merged, k) {
        Json *ring = at(merged, k);
        double size = polygon_signed_area(ring);
        if (size > area) {
            area = size;
            big = ring;
        }
    }
    bool ok = big && outline_stairwell(p, o, l.upper, big, l);
    drop(rings);
    drop(merged);
    return ok;
}

typedef struct {
    V toward;
    double d;
} NearbyFace;
static double flight_angle(V d) {
    return remainder(atan2(d.y, d.x) + PI / 2, 2 * PI);
}
static void set_stair_position(Json *o, V q) {
    setxy(o, v(round(q.x * 1000) / 1000, round(q.y * 1000) / 1000));
}
static bool align_corner(Json *o, V q) {
    NearbyFace faces[64];
    int n = 0;
    Json *walls = get(plan(), "walls");
    double range = fmax(24, num(o, "width"));
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!guarding_wall(w, level_id()))
            continue;
        V a = pt(w, "a"), u = unit(vec(w)), normal = perp(u);
        double len = dist(a, pt(w, "b")), t = dot(sub(q, a), u), sd = dot(sub(q, a), normal),
               d = fabs(sd) - num(w, "thickness") * .5;
        if (len < 1 || t < -6 || t > len + 6 || d < 0 || d > range)
            continue;
        int k = n;
        if (k == COUNT(faces)) {
            k = 0;
            for (int j = 1; j < n; j++)
                if (faces[j].d > faces[k].d)
                    k = j;
            if (faces[k].d <= d)
                continue;
        } else
            n++;
        faces[k] = (NearbyFace){mul(normal, sd >= 0 ? -1 : 1), d};
    }
    NearbyFace side = {0}, ahead = {0};
    double best = INFINITY;
    bool left = is(o, "turn", "left");
    for (int i = 0; i < n; i++)
        for (int j = i + 1; j < n; j++) {
            NearbyFace x = faces[i], y = faces[j];
            if (fabs(dot(x.toward, y.toward)) > .02 || x.d + y.d >= best)
                continue;
            best = x.d + y.d;
            bool swap = (dot(perp(y.toward), x.toward) > 0) != left;
            side = swap ? y : x;
            ahead = swap ? x : y;
        }
    if (!isfinite(best))
        return false;
    V corner = add(q, add(mul(side.toward, side.d), mul(ahead.toward, ahead.d)));
    double rotation = flight_angle(ahead.toward);
    setxy(o, v(0, 0));
    setnum(o, "rotation", 0);
    Bounds box = stair_layout(plan(), o, NULL, NULL).box;
    setnum(o, "rotation", rotation);
    set_stair_position(o, sub(corner, rotate(v(left ? box.hi.x : box.lo.x, box.lo.y), rotation)));
    return true;
}
static bool follow_landing(Json *o, V q) {
    Json *all = get(plan(), "stairs"), *landing = NULL;
    double best = INFINITY;
    V top = {0}, inward = {0};
    EACH (all, i) {
        Json *l = at(all, i);
        if (!is(l, "levelId", level_id()) || !is(l, "type", "landing"))
            continue;
        double angle = num(l, "rotation"), w = num(l, "width") * .5, h = number(l, "length", w * 2) * .5;
        V local = rotate(sub(q, xy(l)), -angle);
        if (fabs(local.x) <= w && fabs(local.y) <= h)
            continue;
        for (int k = 0; k < 2; k++) {
            double u = k ? local.x : local.y, along = k ? local.y : local.x, half = k ? h : w;
            double d = fabs(u) - (k ? w : h);
            if (d < 0 || d > 60 || d >= best || fabs(along) > half)
                continue;
            best = d;
            landing = l;
            double room = fmax(0, half - num(o, "width") * .5);
            along = clamp(along, -room, room);
            V normal = k ? v(copysign(1, u), 0) : v(0, copysign(1, u));
            top = add(xy(l), rotate(add(mul(normal, k ? w : h), k ? v(0, along) : v(along, 0)), angle));
            inward = rotate(mul(normal, -1), angle);
        }
    }
    if (!landing)
        return false;
    setnum(o, "rotation", flight_angle(inward));
    setnum(o, "rise", stair_layout(plan(), landing, NULL, NULL).rise);
    StairLayout l = stair_layout(plan(), o, NULL, NULL);
    unset(o, "rise");
    set_stair_position(o, sub(top, mul(inward, l.treads * l.tread)));
    return true;
}
typedef struct {
    StairLayout layout;
    V axis[2], center, start[2];
    double best[2], reach;
    bool both, spiral;
} StairSnap;
static bool on_cap(V a, V b, const V cap[2]) {
    V u = unit(sub(cap[1], cap[0]));
    return fabs(cross(u, sub(a, cap[0]))) < .5 && fabs(cross(u, sub(b, cap[0]))) < .5;
}
static void align_stair_edge(StairSnap *s, V a, V b) {
    if (dist(a, b) < 6 || (!s->spiral && (on_cap(a, b, s->layout.bottom) || on_cap(a, b, s->layout.top))))
        return;
    V u = unit(sub(b, a));
    int j = fabs(dot(s->axis[0], perp(u))) > .98 ? 0 : 1;
    if (j && !s->both)
        return;
    Json *walls = get(plan(), "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!guarding_wall(w, level_id()))
            continue;
        V x = pt(w, "a"), dir = unit(vec(w)), normal = perp(dir);
        double local = dot(normal, s->axis[j]);
        if (fabs(cross(dir, u)) > .01 || fabs(local) <= .99)
            continue;
        double target = (dot(sub(s->center, x), normal) >= 0 ? .5 : -.5) * num(w, "thickness");
        double off = target - dot(sub(a, x), normal);
        if (fabs(off) > s->reach || fabs(off * local) >= fabs(s->best[j]))
            continue;
        double start = dot(sub(a, x), dir), end = dot(sub(b, x), dir);
        if (fmin(dist(x, pt(w, "b")), fmax(start, end)) - fmax(0, fmin(start, end)) >= 6)
            s->best[j] = off * local;
    }
}
static void align_piece(void *ctx, const Tread *t) {
    StairSnap *s = ctx;
    if (t->flight) {
        if (t->first_step)
            memcpy(s->start, t->front, sizeof s->start);
        if (t->last_step) {
            align_stair_edge(s, s->start[0], s->start[1]);
            for (int i = 0; i < 2; i++)
                align_stair_edge(s, s->start[i], t->back[i]);
            align_stair_edge(s, t->back[0], t->back[1]);
        }
    } else
        for (int i = 0; i < t->count; i++)
            align_stair_edge(s, t->points[i], t->points[(i + 1) % t->count]);
}
static void align_stair_walls(Json *o) {
    if (!count(get(plan(), "walls")))
        return;
    double angle = num(o, "rotation");
    StairSnap snap0 = {.layout = stair_layout(plan(), o, NULL, NULL),
                       .axis = {rotate(v(1, 0), angle), rotate(v(0, -1), angle)},
                       .best = {INFINITY, INFINITY},
                       .reach = clamp(14 / fmax(tool_zoom(), .01), 2, 18),
                       .both = !is(o, "type", "straight") && !is(o, "type", "ramp"),
                       .spiral = is(o, "type", "spiral")};
    snap0.center = mul(add(snap0.layout.box.lo, snap0.layout.box.hi), .5);
    stair_layout(plan(), o, align_piece, &snap0);
    V q = xy(o);
    for (int j = 0; j < 2; j++)
        if (isfinite(snap0.best[j]))
            q = add(q, mul(snap0.axis[j], snap0.best[j]));
    set_stair_position(o, q);
}
static int stair_index(void) {
    return app.variant == STAIR_KIND ? 8 : app.stair_kind;
}
bool rotate_stair_tool(bool back) {
    if (app.tool != STAIR || app.drag || app.view != PLAN_VIEW)
        return false;
    double *a = &app.stair_preset.rotation[stair_index()];
    *a = remainder(*a + (back ? -PI / 2 : PI / 2), 2 * PI);
    redraw();
    return true;
}
static int active_stair_kind(void) {
    return app.stair_kind == 1 && flag(get(app.prefs, "stairs.newShaped"), "winders") ? 3 : app.stair_kind;
}
static Json *stair_template(int k, Json *shape) {
    StairPreset *preset = &app.stair_preset;
    Json *o = stair_seed(plan(), floor_data(), k);
    if (!o)
        return NULL;
    if (preset->width[k] > 0)
        setnum(o, "width", preset->width[k]);
    if (k == 7)
        setnum(o, "length", num(o, "width"));
    if (k < 6 && k != 4 && preset->tread > 0)
        setnum(o, "tread", preset->tread);
    if (*preset->style)
        setstr(o, "railStyle", preset->style);
    if (k >= 1 && k <= 3 && is(shape, "turn", "left"))
        setstr(o, "turn", "left");
    if (k == 2) {
        setnum(o, "gap", clamp(number(shape, "gap", 4), 0, 120));
        if (flag(shape, "splitLanding"))
            setbool(o, "splitLanding", true);
    }
    if (k != 7 && k != 4 && *preset->rails) {
        setbool(o, "railLeft", !SAME(preset->rails, "none") && !SAME(preset->rails, "right"));
        setbool(o, "railRight", !SAME(preset->rails, "none") && !SAME(preset->rails, "left"));
    }
    return o;
}
static Json *stair_sample(void) {
    return stair_template(active_stair_kind(), get(app.prefs, "stairs.newShaped"));
}
Json *stair_draft(V a, V b, bool freehand, bool down) {
    int k = active_stair_kind();
    Json *o = stair_sample();
    if (!o)
        return NULL;
    double angle = app.stair_preset.rotation[stair_index()];
    bool dragged = dist(a, b) >= 12, follow = app.variant == STAIR_KIND, run = !follow && (k == 0 || k == 6);
    bool descending = run && (down || app.stair_down);
    if (dragged && (run || (k >= 1 && k <= 5)))
        angle = flight_angle(descending ? sub(a, b) : sub(b, a));
    setnum(o, "rotation", angle);
    V right = rotate(v(1, 0), angle), forward = rotate(v(0, -1), angle);
    V origin = k >= 1 && k <= 5 ? a : b;
    if (k == 7 && dragged) {
        setnum(o, "width", clamp(round(fabs(dot(sub(b, a), right))), 12, 240));
        setnum(o, "length", clamp(round(fabs(dot(sub(b, a), forward))), 12, 1200));
        origin = mul(add(a, b), .5);
    } else if (k == 5) {
        double r = num(o, "innerRadius") + clamp(number(o, "walkline", 12), 1, num(o, "width"));
        origin = add(origin, mul(right, is(o, "turn", "left") ? -r : r));
    } else if (run && dragged && !descending)
        origin = a;
    set_stair_position(o, origin);
    if (descending)
        setbool(o, "down", true);
    if (run && dragged) {
        if (k == 6)
            setnum(o, "length", clamp(round(dist(a, b)), 12, 1200));
        else
            fit_stair_run(plan(), o, round(dist(a, b)), true);
    }
    if (descending) {
        StairLayout l = stair_layout(plan(), o, NULL, NULL);
        set_stair_position(o, sub(dragged ? a : b, mul(forward, k == 6 ? l.tread : l.tread * l.treads)));
    }
    if (freehand || k == 7)
        return o;
    if (follow && follow_landing(o, b))
        return o;
    if (!dragged && k >= 1 && k <= 3 && align_corner(o, a))
        return o;
    align_stair_walls(o);
    return o;
}
static void describe_stair(Json *o, StairLayout l, char summary[256]) {
    char rise[64], tread[64], width[64];
    plan_length(rise, l.risers ? l.riser : l.rise, plan());
    plan_length(tread, l.tread, plan());
    plan_length(width, num(o, "width"), plan());
    if (l.risers)
        snprintf(summary, 256, "%s%d risers at %s, tread %s%s", l.down ? "Down, " : "", l.risers, rise, tread,
                 l.high_riser    ? " (high risers)"
                 : l.short_tread ? " (short treads)"
                                 : "");
    else if (is(o, "type", "ramp"))
        snprintf(summary, 256, "%sRise %s, run %s (1 in %.1f)", l.down ? "Down, " : "", rise, tread,
                 l.tread / fmax(l.rise, .001));
    else
        snprintf(summary, 256, "%s x %s, height %s", width, tread, rise);
}

void stair_summary(Json *o, char summary[256]) {
    describe_stair(o, stair_layout(plan(), o, NULL, NULL), summary);
}
static void stair_diagram(HDC dc, RECT r, Json *draft, void *context) {
    int tool = *(int *)context;
    // Preview a standalone stair on this floor. Existing landings and walls
    // near the drawing origin must not move or change the example.
    Json *sample = node(OBJECT), *levels = put(sample, "levels", node(ARRAY));
    Json *cfg = put(sample, "settings", node(OBJECT));
    put(cfg, "stairs", copy(get(settings(plan()), "stairs")));
    setnum(cfg, "floorThickness", number(settings(plan()), "floorThickness", 12));
    setnum(cfg, "grade", number(settings(plan()), "grade", grade_height(plan())));
    Json *all = get(plan(), "levels");
    EACH (all, i) {
        Json *level = at(all, i), *l = push(levels, node(OBJECT));
        setstr(l, "id", id(level));
        setstr(l, "kind", text(level, "kind"));
        setnum(l, "elevation", num(level, "elevation"));
        setnum(l, "height", number(level, "height", 96));
    }
    if (tool == 1)
        setstr(draft, "type", flag(draft, "winders") ? "winder" : "l");
    if (tool == 7)
        setnum(draft, "length", num(draft, "width"));
    if (tool != 4 && tool != 7) {
        setbool(draft, "railLeft", !is(draft, "rails", "none") && !is(draft, "rails", "right"));
        setbool(draft, "railRight", !is(draft, "rails", "none") && !is(draft, "rails", "left"));
    }
    if ((tool == 0 && app.variant != STAIR_KIND || tool == 6) && app.stair_down)
        setbool(draft, "down", true);
    StairLayout layout = stair_layout(sample, draft, NULL, NULL);
    theme_fill(dc, &r, ui_palette.field);
    int state = SaveDC(dc);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, ui_palette.text);
    char buf[256];
    wchar_t line[256];
    describe_stair(draft, layout, buf);
    wide(line, COUNT(line), buf);
    RECT text0 = r;
    InflateRect(&text0, -8, -8);
    int h = DrawTextW(dc, line, -1, &text0, DT_CALCRECT | DT_WORDBREAK | DT_CENTER | DT_NOPREFIX);
    text0.bottom = r.bottom - 8;
    text0.top = text0.bottom - h;
    text0.right = r.right - 8;
    DrawTextW(dc, line, -1, &text0, DT_WORDBREAK | DT_CENTER | DT_NOPREFIX);
    r.bottom = text0.top - 8;
    draw_stair_example(dc, r, sample, draft, layout);
    RestoreDC(dc, state);
    drop(sample);
}
static bool stair_options_for(HWND owner, int tool, bool shape_only, Json *staged) {
    StairPreset *preset = &app.stair_preset;
    Json *shape = staged ? staged : get(app.prefs, "stairs.newShaped");
    int k = tool == 1 && flag(shape, "winders") ? 3 : tool;
    Json *o = stair_template(k, shape);
    if (!o)
        return false;
    setstr(o, "rails", *preset->rails ? preset->rails : "both");
    setbool(o, "onlyOnDoubleClick", flag(shape, "onlyOnDoubleClick"));
    setbool(o, "winders", flag(shape, "winders"));
    Setting f[12];
    int n = 0;
    if (k >= 1 && k <= 3) {
        f[n++] = (Setting){
            L"Shape", "turn", L"Default direction", CHOICE, 0, 0, 0, "right=Clockwise|left=Counterclockwise"};
        if (tool == 1)
            f[n++] = (Setting){L"Shape", "winders", L"Make winders", CHECK_BOX};
        if (k == 2) {
            f[n++] = (Setting){L"Shape", "gap", L"Gap", DISTANCE, 4, 0, 120};
            f[n++] = (Setting){L"Shape", "splitLanding", L"Split landing", CHECK_BOX};
        }
        f[n++] = (Setting){L"Shape", "onlyOnDoubleClick", L"Show only on double-click", CHECK_BOX};
    }
    if (!shape_only) {
        if (k != 4)
            f[n++] = (Setting){L"Size", "width", k == 7 ? L"Size on click" : L"Width", POSITIVE, 36, 12, 240};
        if (k < 6 && k != 4)
            f[n++] = (Setting){L"Size", "tread", L"Tread depth", POSITIVE, 10.5, 6, 20};
        if (k != 7 && k != 4)
            f[n++] =
                (Setting){L"Size", "rails", L"Railings", CHOICE,
                          0,       0,       0,           "both=Both sides|left=Left|right=Right|none=None"};
        if (k != 7)
            f[n++] = (Setting){L"Size", "railStyle", L"Railing style", CHOICE, 0, 0, 0, RAIL_STYLES};
    }

    Json *before = copy(o);
    Inspector ui = {shape_only ? L"New Shaped Staircase"
                    : k == 7   ? L"New Landing"
                    : k == 6   ? L"New Ramp"
                               : L"New Staircase",
                    o,
                    f,
                    n,
                    owner,
                    .diagram = stair_diagram,
                    .context = &tool};
    bool ok = inspect_settings(&ui);
    if (ok) {
        if (k >= 1 && k <= 3) {
            Json *changed_shape = shape && shape->kind == OBJECT ? copy(shape) : node(OBJECT);
            setstr(changed_shape, "turn", text(o, "turn"));
            setbool(changed_shape, "winders", flag(o, "winders"));
            setbool(changed_shape, "onlyOnDoubleClick", flag(o, "onlyOnDoubleClick"));
            if (k == 2) {
                setnum(changed_shape, "gap", num(o, "gap"));
                setbool(changed_shape, "splitLanding", flag(o, "splitLanding"));
            }
            if (staged) {
                merge_fields(staged, changed_shape);
                drop(changed_shape);
            } else if (json_stamp(0, shape) != json_stamp(0, changed_shape)) {
                put(app.prefs, "stairs.newShaped", changed_shape);
                preferences_save();
            } else
                drop(changed_shape);
        }
        if (!shape_only) {
            // Unedited dimensions continue following plan defaults.
            if (k != 4 && num(o, "width") != num(before, "width"))
                preset->width[active_stair_kind()] = num(o, "width");
            if (k != 4 && k < 6 && num(o, "tread") != num(before, "tread"))
                preset->tread = num(o, "tread");
            if (k != 7 && k != 4 && !is(before, "rails", text(o, "rails")))
                snprintf(preset->rails, sizeof preset->rails, "%s", text(o, "rails"));
            if (k != 7 && !is(before, "railStyle", text(o, "railStyle")))
                snprintf(preset->style, sizeof preset->style, "%s", text(o, "railStyle"));
        }
        if (!staged) {
            update_ui();
            redraw();
        }
    }
    drop(before);
    drop(o);
    return ok;
}
static bool stair_options(bool shape_only) {
    return stair_options_for(NULL, app.stair_kind, shape_only, NULL);
}

typedef struct {
    Json *shape;
    bool edited, reset;
} StairDefaults;
static const Setting stair_fields[] = {
    {L"Stairs", "stairs.width", L"Width", POSITIVE, 36, 12, 240},
    {L"Stairs", "stairs.tread", L"Tread depth", POSITIVE, 10.5, 4, 30},
    {L"Stairs", "stairs.nosing", L"Nosing", DISTANCE, 1, 0, 3},
    {L"Stairs", "stairs.stringers", L"Stringers", CHOICE, 0, 0, 0, STRINGERS},
    {L"Stairs", "stairs.railHeight", L"Railing height", POSITIVE, 36, 24, 60},
    {L"Stairs", "stairs.railStyle", L"Railing style", CHOICE, 0, 0, 0, RAIL_STYLES},
    {L"Stairs", "_shape", L"Direction and landing", ACTION_FIELD, 0, 0, 0, "New Shaped Staircase..."},
    {L"Stairs", "_resetStairs", L"Stairs and ramps", ACTION_FIELD, 0, 0, 0, "Reset Stair Defaults"},
    {L"Fit", "stairs.targetRiser", L"Preferred riser", POSITIVE, 6.75, 1, 30},
    {L"Fit", "stairs.maxRiser", L"Maximum riser", POSITIVE, 7.75, 1, 30},
    {L"Fit", "stairs.minTread", L"Minimum tread", POSITIVE, 10, 4, 30},
    {L"Fit", "stairs.headroom", L"Headroom", POSITIVE, 80, 1, 300}};
static const char *stair_choice(const Setting *field0) {
    return SAME(field0->path, "stairs.stringers") ? "closed" : "balusters";
}
static void edit_stair_defaults(HWND h, Json *changes, void *context) {
    StairDefaults *d = context;
    if (flag(changes, "_shape") && stair_options_for(h, 2, true, d->shape))
        d->edited = true;
    if (!flag(changes, "_resetStairs"))
        return;
    d->reset = true;
    for (int i = 0; i < COUNT(stair_fields); i++) {
        const Setting *f = stair_fields + i;
        if (f->type == ACTION_FIELD)
            continue;
        if (f->type == CHOICE)
            setstr(changes, f->path, stair_choice(f));
        else
            setnum(changes, f->path, f->initial);
        refresh_inspector_field(h, f->path);
    }
}
static void stair_defaults(void) {
    Json *settings0 = settings(plan()), *draft = node(OBJECT), *shape = get(app.prefs, "stairs.newShaped");
    put(draft, "stairs", copy(get(settings0, "stairs")));
    StairDefaults context = {shape && shape->kind == OBJECT ? copy(shape) : node(OBJECT)};
    Inspector ui = {
        L"Stair and Ramp Defaults",    draft, stair_fields, COUNT(stair_fields), .context = &context,
        .on_edit = edit_stair_defaults};
    if (inspect_settings(&ui)) {
        Json *stairs = get(draft, "stairs");
        if (context.reset) {
            for (int i = 0; i < COUNT(stair_fields); i++) {
                const Setting *f = stair_fields + i;
                Json *value = property(draft, f->path);
                if (!value || f->type == ACTION_FIELD)
                    continue;
                if (f->type == CHOICE ? SAME(str(value), stair_choice(f)) : value->number == f->initial)
                    unset(stairs, value->key);
            }
        }
        if (count(stairs))
            put(settings0, "stairs", copy(stairs));
        else
            unset(settings0, "stairs");
        if (context.edited) {
            put(app.prefs, "stairs.newShaped", copy(context.shape));
            preferences_save();
        }
        changed(true);
    }
    drop(context.shape);
    drop(draft);
}
bool stair_command(int cmd) {
    if (cmd >= STAIR_KIND && cmd < STAIR_KIND + COUNT(stair_types)) {
        start_variant(STAIR, cmd, NULL);
        app.stair_kind = cmd - STAIR_KIND;
        if ((app.stair_kind == 1 || app.stair_kind == 2) &&
            !flag(get(app.prefs, "stairs.newShaped"), "onlyOnDoubleClick") && app.main && !stair_options(true))
            set_tool(SELECT_TOOL);
        update_ui();
        redraw();
        return true;
    }
    if (cmd == NEW_SHAPED_STAIR) {
        if (app.tool == STAIR && (app.stair_kind == 1 || app.stair_kind == 2))
            stair_options(true);
        return true;
    }
    if (cmd == NEW_STAIR_OPTIONS || cmd == RESET_STAIR_OPTIONS) {
        if (app.tool == STAIR) {
            if (cmd == NEW_STAIR_OPTIONS)
                stair_options(false);
            else {
                StairPreset defaults = {0};
                memcpy(defaults.rotation, app.stair_preset.rotation, sizeof defaults.rotation);
                app.stair_preset = defaults;
                update_ui();
                redraw();
            }
        }
        return true;
    }
    if (cmd == STAIR_DEFAULTS) {
        stair_defaults();
        return true;
    }
    if (cmd == DRAW_RAILING) {
        start_variant(HALF_WALL, DRAW_RAILING, NULL);
        return true;
    }
    if (cmd == STAIR_DOWN) {
        app.stair_down = !app.stair_down;
        update_ui();
        redraw();
        return true;
    }
    if (cmd != MAKE_WELL && cmd != ADD_STAIR_BREAK && cmd != REMOVE_STAIR_BREAK)
        return false;
    Json *p = plan(), *o = app.sel;
    if (!o || find_id(get(p, "stairs"), id(o)) != o || is(o, "type", "landing") || is(o, "type", "ramp")) {
        notice(L"Select a flight of stairs first.");
        return true;
    }
    if (cmd == MAKE_WELL) {
        StairLayout layout = stair_layout(p, o, NULL, NULL);
        if (!layout.upper || flag(o, "down")) {
            notice(L"Choose stairs that rise toward an upper floor.");
            return true;
        }
        if (!option(o, "autoStairwell", true)) {
            notice(L"This stair already has a manual stairwell.");
            return true;
        }
        if (!needs_stairwell(p, o, layout)) {
            if (!item_locked(o))
                notice(L"This stair does not need an opening in the floor above.");
            return true;
        }
        changed(create_stairwell(p, o));
        return true;
    }
    bool edited = false;
    for (int i = 0; i < selection_count(); i++) {
        Json *st = selected_at(i);
        if (item_locked(st) || !SAME(entity_group(p, st), "stairs") || is(st, "type", "landing") ||
            is(st, "type", "ramp"))
            continue;
        if (cmd == REMOVE_STAIR_BREAK)
            setbool(st, "breakline", false);
        else
            unset(st, "breakline");
        edited = true;
    }
    if (edited)
        changed(true);
    return true;
}

static const Setting rail_finishes[] = {{L"Materials", "_finish.rail", L"Handrail", CHOICE},
                                        {L"Materials", "_finish.baluster", L"Balusters or cables", CHOICE},
                                        {L"Materials", "_finish.newel", L"Newel posts", CHOICE},
                                        {L"Materials", "_finish.panel", L"Panels or half-wall", CHOICE},
                                        {L"Materials", "_clear", L"Restore original materials", CHECK_BOX}};
static void railing_dialog(Json *o) {
    const Setting f[] = {
        {L"General", "height", L"Height", POSITIVE, 36, 1, 300},
        {L"General", "thickness", L"Width", POSITIVE, 3.5, .5, 48},
        {L"General", "railStyle", L"Railing style", CHOICE, 0, 0, 0, RAIL_STYLES},
        {L"General", "newelSpacing", L"Post spacing (0 for ends)", DISTANCE, 72, 0, 480},
        {L"General", "balusterSpacing", L"Baluster spacing", POSITIVE, 4, 1, 72},
        {L"General", "noRoomDef", L"Ignore for room detection", CHECK_BOX},
        {L"General", "label", L"Label", LABEL},
        {L"Posts and Rails", "newels", L"Newel posts", CHECK_BOX, 1},
        {L"Posts and Rails", "newelWidth", L"Newel width", POSITIVE, rail_post_width(o), 1, 12},
        {L"Posts and Rails", "balusterWidth", L"Baluster width", POSITIVE, 1.25, .5, 6},
        {L"Posts and Rails", "handrailWidth", L"Handrail width", POSITIVE, 2.5, 1, 8},
        {L"Posts and Rails", "handrailHeight", L"Handrail height", POSITIVE, 1.75, .75, 8}};
    Json *t = copy(o);
    setstr(t, "railStyle", rail_style(o));
    Setting fields[COUNT(f) + COUNT(rail_finishes) + 1];
    memcpy(fields, f, sizeof(f));
    int n = COUNT(f);
    Range1 gaps[256];
    int total = rail_gaps(plan(), o, gaps, COUNT(gaps));
    char info[512] = {0};
    if (total) {
        for (int j = 0; j < total; j++) {
            size_t used = strlen(info);
            if (used + 70 > sizeof info) {
                strcat(info, ", ...");
                break;
            }
            char length0[64];
            plan_length(length0, gaps[j].hi - gaps[j].lo, plan());
            snprintf(info + used, sizeof(info) - used, "%s%s", j ? ", " : "", length0);
        }
        fields[n++] = (Setting){L"Posts and Rails", "_railGaps", L"Stair openings", READ_FIELD, 0, 0, 0, info};
    }
    memcpy(fields + n, rail_finishes, sizeof(rail_finishes));
    Inspector ui = {L"Railing Specification", t, fields, n + COUNT(rail_finishes)};
    if (inspect_finishes(&ui, o)) {
        merge_fields(o, t);
        changed(true);
    }
    drop(t);
}
#define EDGE_OPTIONS "auto=Automatic|on=On|off=Off"
#define BREAK_OPTIONS "normal=Normal|outline=Outline|nothing=Nothing"
bool stair_specification(Json *o) {
    if (!o)
        return false;
    if (is(o, "kind", "railing")) {
        railing_dialog(o);
        return true;
    }
    if (find_id(get(plan(), "stairs"), id(o)) != o)
        return false;
    StairLayout l = stair_layout(plan(), o, NULL, NULL);
    bool ramp = is(o, "type", "ramp"), platform = is(o, "type", "landing"), regular = !ramp && !platform,
         spiral = is(o, "type", "spiral"), arc = spiral || is(o, "type", "curved"), u = is(o, "type", "u"),
         winder = is(o, "type", "winder"), split = u || is(o, "type", "l") || winder;
    Json *t = copy(o);
    const char *key[] = {"bottom", "rise", "risers", "split", "breakAt"};
    const char *automatic[] = {"autoBottom", "autoRise", "autoCount", "autoSplit", "autoBreak"};
    const double initial[] = {l.base, l.rise, l.risers, fmax(1, floor(l.risers * .5)),
                              l.has_break ? l.break_at : l.path * .5};
    for (int i = 0; i < COUNT(key); i++) {
        bool missing = !get(o, key[i]);
        setbool(t, automatic[i], missing);
        if (missing)
            setnum(t, key[i], initial[i]);
    }
    setstr(t, "above",
           is(o, "displayAbove", "always")   ? "always"
           : option(o, "displayAbove", true) ? "auto"
                                             : "never");
    Setting f[96 + COUNT(rail_finishes)];
    int n = 0;
#define ADD_FIELD(...)                                                                                         \
    f[n++] = (Setting) {                                                                                       \
        __VA_ARGS__                                                                                            \
    }
    if (regular) {
        setstr(t, "_shape", text(o, "type"));
        ADD_FIELD(L"General", "_shape", L"Shape", CHOICE, 0, 0, 0,
                  "straight=Straight|l=L-shaped (landing)|winder=L-shaped "
                  "(winders)|u=U-shaped|spiral=Spiral|curved=Curved");
    }
    if (!platform) {
        setbool(t, "_lock", app.stair_lock_top);
        ADD_FIELD(L"General", "_lock", L"Lock top position", CHECK_BOX);
        ADD_FIELD(L"General", "_reverse", L"Reverse direction", CHECK_BOX);
    }
    ADD_FIELD(L"General", "width", L"Width", POSITIVE, 36, 12, 240);
    if (!regular)
        ADD_FIELD(L"General", "length", L"Length", POSITIVE, platform ? 39 : 360, 12, 1200);
    if (!platform)
        ADD_FIELD(L"General", "down", L"Down from this floor", CHECK_BOX);
    if (split || arc)
        ADD_FIELD(L"General", "turn", L"Turn", CHOICE, 0, 0, 0, "right=Right|left=Left");
    ADD_FIELD(L"General", "x", L"X", DISTANCE, 0, -1e6, 1e6);
    ADD_FIELD(L"General", "y", L"Y", DISTANCE, 0, -1e6, 1e6);
    ADD_FIELD(L"General", "rotation", L"Rotation (degrees)", DEGREES, 0, -360, 360);
    ADD_FIELD(L"General", "label", L"Label", LABEL);
    ADD_FIELD(L"Heights", "autoBottom", L"Automatic bottom", CHECK_BOX);
    ADD_FIELD(L"Heights", "bottom", L"Bottom elevation", DISTANCE, 0, -1e6, 1e6);
    ADD_FIELD(L"Heights", "autoRise", L"Automatic rise", CHECK_BOX);
    ADD_FIELD(L"Heights", "rise", L"Total rise", POSITIVE, 0, 1, 600);
    if (regular) {
        ADD_FIELD(L"Heights", "autoCount", L"Best fit", CHECK_BOX);
        ADD_FIELD(L"Heights", "risers", L"Number of risers", INTEGER, 0, winder ? 5 : split ? 3 : 2, 80);
        ADD_FIELD(L"Heights", "treadLock", L"When resizing", CHOICE, 0, 0, 0,
                  "auto=Automatic treads|depth=Keep tread depth|count=Keep tread count");
        ADD_FIELD(L"Treads", "tread", L"Tread depth", POSITIVE, 10.5, 4, 30);
        ADD_FIELD(L"Treads", "nosing", L"Nosing", DISTANCE, 1, 0, 3);
        ADD_FIELD(L"Treads", "treadThickness", L"Tread thickness", POSITIVE, 1, .5, 4);
        ADD_FIELD(L"Treads", "nosingAtTop", L"Nosing at top", CHECK_BOX, 1);
        ADD_FIELD(L"Treads", "riserAtTop", L"Riser at top", CHECK_BOX, 1);
        ADD_FIELD(L"Treads", "openRisers", L"Open risers", CHECK_BOX);
        if (arc)
            ADD_FIELD(L"Treads", "innerRadius", L"Inner radius", POSITIVE, spiral ? 2.25 : 48, spiral ? 1 : 6,
                      600);
        if (spiral)
            ADD_FIELD(L"Treads", "treadAngle", L"Degrees per tread", REAL_VALUE, 30, 10, 60);
        if (split) {
            ADD_FIELD(L"Landing", "autoSplit", L"Balance flights", CHECK_BOX);
            ADD_FIELD(L"Landing", "split", L"First flight risers", INTEGER, 0, 1, 80);
            if (u) {
                ADD_FIELD(L"Landing", "gap", L"Gap", DISTANCE, 4, 0, 120);
                ADD_FIELD(L"Landing", "splitLanding", L"Split landing", CHECK_BOX);
            }
        }
        ADD_FIELD(L"Style", "stringers", L"Stringers", CHOICE, 0, 0, 0, STRINGERS);
        ADD_FIELD(L"Style", "stringerAbove", L"Above nosing", DISTANCE, 2, 0, 12);
        ADD_FIELD(L"Style", "stringerBelow", L"Below tread", POSITIVE, 11, 1, 24);
        ADD_FIELD(L"Style", "runnerWidth", L"Runner width (0 for none)", DISTANCE, 0, 0, 240);
        ADD_FIELD(L"Style", "runnerTucked", L"Tuck runner", CHECK_BOX, 1);
    }
    ADD_FIELD(L"Style", "openUnderneath", L"Open underneath", CHECK_BOX, 1);
    ADD_FIELD(L"Style", "skirtInset", L"Skirt inset", DISTANCE, 0, -6, 119);
    ADD_FIELD(L"Railing", "railLeft", platform ? L"Rail open edges" : L"Left railing", CHECK_BOX, !platform);
    if (!platform) {
        ADD_FIELD(L"Railing", "railRight", L"Right railing", CHECK_BOX, 1);
        ADD_FIELD(L"Railing", "wallRailLeft", L"Left wall handrail", CHECK_BOX);
        ADD_FIELD(L"Railing", "wallRailRight", L"Right wall handrail", CHECK_BOX);
        ADD_FIELD(L"Railing", "railHeight", L"Rail height", POSITIVE, 36, 24, 60);
        ADD_FIELD(L"Railing", "railOpenings", L"Open intersecting rails", CHECK_BOX, 1);
    }
    ADD_FIELD(L"Railing", "railStyle", L"Infill", CHOICE, 0, 0, 0, RAIL_STYLES);
    ADD_FIELD(L"Railing", "landingRailHeight", L"Landing rail height", POSITIVE, 36, 24, 60);
    ADD_FIELD(L"Railing", "railOffset", L"Rail offset", DISTANCE, 0, -6, 12);
    ADD_FIELD(L"Posts and Rails", "newels", L"Newels", CHECK_BOX, 1);
    ADD_FIELD(L"Posts and Rails", "newelWidth", L"Newel width", POSITIVE, 3.5, 1, 12);
    ADD_FIELD(L"Posts and Rails", "balusterWidth", L"Baluster width", POSITIVE, 1.25, .5, 6);
    ADD_FIELD(L"Posts and Rails", "balustersPerTread", L"Balusters per tread", INTEGER, 2, 1, 4);
    ADD_FIELD(L"Posts and Rails", "handrailWidth", L"Handrail width", POSITIVE, 2.5, 1, 8);
    ADD_FIELD(L"Posts and Rails", "handrailHeight", L"Handrail height", POSITIVE, 1.75, .75, 8);
    if (platform) {
        const char *edges[] = {"railEdges.edge:0", "railEdges.edge:1", "railEdges.edge:2", "railEdges.edge:3"};
        const wchar_t *names[] = {L"Front", L"Right", L"Back", L"Left"};
        for (int i = 0; i < 4; i++)
            ADD_FIELD(L"Edges", edges[i], names[i], CHOICE, 0, 0, 0, EDGE_OPTIONS);
    } else {
        const char *keys[][2] = {{"railEdges.left:f1", "railEdges.right:f1"},
                                 {"railEdges.left:f2", "railEdges.right:f2"},
                                 {"railEdges.left:land-side", "railEdges.right:land-side"},
                                 {"railEdges.left:land-back", "railEdges.right:land-back"},
                                 {"railEdges.left:land-far", "railEdges.right:land-far"},
                                 {"railEdges.left:gap", "railEdges.right:gap"},
                                 {"railEdges.left:winders", "railEdges.right:winders"},
                                 {"railEdges.left:arc", "railEdges.right:arc"}};
        const wchar_t *names[] = {L"First flight",     L"Second flight", L"Landing side", L"Landing back",
                                  L"Landing far side", L"Gap",           L"Winders",      L"Arc"};
        bool shown[] = {!arc, split, split && !winder, split && !winder, u, u, winder, arc};
        for (int j = 0; j < 2; j++)
            for (int i = 0; i < COUNT(keys); i++)
                if (shown[i])
                    ADD_FIELD(j ? L"Right Edges" : L"Left Edges", keys[i][j], names[i], CHOICE, 0, 0, 0,
                              EDGE_OPTIONS);
    }
    ADD_FIELD(L"Plan Display", "above", L"Floor above", CHOICE, 0, 0, 0,
              "auto=Automatic|always=Always|never=Never");
    ADD_FIELD(L"Plan Display", "autoStairwell", L"Cut stairwell", CHECK_BOX, 1);
    if (regular) {
        ADD_FIELD(L"Plan Display", "showWalkline", L"Show walkline", CHECK_BOX);
        ADD_FIELD(L"Plan Display", "walkline", L"Walkline inset", POSITIVE, 12, 1, 240);
        ADD_FIELD(L"Plan Display", "breakline", L"Breakline", CHECK_BOX, 1);
        ADD_FIELD(L"Plan Display", "autoBreak", L"Automatic break", CHECK_BOX);
        ADD_FIELD(L"Plan Display", "breakAt", L"Distance from start", DISTANCE, 0, 0, 1200);
        ADD_FIELD(L"Plan Display", "breakAfter", L"After break", CHOICE, 1, 0, 0, BREAK_OPTIONS);
        ADD_FIELD(L"Plan Display", "breakBefore", L"Before on floor above", CHOICE, 2, 0, 0, BREAK_OPTIONS);
    }
    ADD_FIELD(L"Materials", "_finish.tread",
              ramp       ? L"Ramp surface"
              : platform ? L"Landing surface"
                         : L"Treads",
              CHOICE);
    if (!ramp)
        ADD_FIELD(L"Materials", "_finish.riser", L"Risers", CHOICE);
    if (!platform && !spiral)
        ADD_FIELD(L"Materials", "_finish.stringer", L"Stringers and skirts", CHOICE);
    if (regular)
        ADD_FIELD(L"Materials", "_finish.runner", L"Runner", CHOICE);
    memcpy(f + n, rail_finishes, sizeof(rail_finishes));
    n += COUNT(rail_finishes);
#undef ADD_FIELD
    wchar_t title[180];
    if (regular)
        swprintf(title, COUNT(title), L"Stair Specification (%d risers, %.2f in each)%ls", l.risers, l.riser,
                 l.high_riser    ? L" - High risers"
                 : l.short_tread ? L" - Short treads"
                                 : L"");
    else
        wcscpy(title, platform ? L"Landing Specification" : L"Ramp Specification");
    Inspector ui = {title, t, f, n};
    if (inspect_finishes(&ui, o)) {
        if (platform)
            setbool(t, "railRight", flag(t, "railLeft"));
        if (is(t, "above", "always"))
            setstr(t, "displayAbove", "always");
        else if (is(t, "above", "never"))
            setbool(t, "displayAbove", false);
        else {
            unset(t, "displayAbove");
            unset(o, "displayAbove");
        }
        unset(t, "above");
        for (int i = 0; i < COUNT(key); i++) {
            if (flag(t, automatic[i]) && fabs(num(t, key[i]) - number(o, key[i], initial[i])) < .0001) {
                unset(t, key[i]);
                unset(o, key[i]);
            }
            unset(t, automatic[i]);
        }
        if (is(t, "treadLock", "auto")) {
            unset(t, "treadLock");
            unset(o, "treadLock");
        }
        Json *edges = get(t, "railEdges");
        for (int i = count(edges) - 1; i >= 0; i--)
            if (SAME(str(at(edges, i)), "auto"))
                remove_at(edges, i);
        if (!count(edges)) {
            unset(o, "railEdges");
            unset(t, "railEdges");
        }
        if (num(t, "runnerWidth") > num(t, "width"))
            setnum(t, "runnerWidth", num(t, "width"));
        if (num(t, "skirtInset") > num(t, "width") * .5 - 1)
            setnum(t, "skirtInset", num(t, "width") * .5 - 1);
        bool lock_top = !platform && flag(t, "_lock");
        if (!platform)
            app.stair_lock_top = lock_top;
        bool moved = dist(xy(t), xy(o)) > .0001;
        if (regular)
            convert_stair(plan(), t, text(t, "_shape"));
        if (flag(t, "_reverse"))
            reverse_stair(plan(), t);
        if (lock_top && !moved) {
            StairLayout after = stair_layout(plan(), t, NULL, NULL);
            V delta = mul(sub(add(l.top[0], l.top[1]), add(after.top[0], after.top[1])), .5);
            set_stair_position(t, add(xy(t), delta));
        }
        unset(t, "_reverse");
        unset(t, "_shape");
        unset(t, "_lock");
        Json old = *o;
        *o = *t;
        *t = old;
        changed(true);
    }
    drop(t);
    return true;
}
