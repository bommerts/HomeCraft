#include "desktop.h"

#define TOP_CAP 4096
#define SPLASH_CAP 16384

typedef struct {
    Cabinet c;
    Footprint fp;
    Bounds box;
    int root;
    unsigned shared;
    bool bridge, filler;
    double bottom, thickness;
    const char *material;
} Unit;
typedef struct {
    V a, b, u, n;
    Json *owner, *wall;
    double offset;
    bool splash, exposed;
} Edge;
typedef struct {
    Json *plan, *level;
    Kitchen *k;
    Unit *parts;
    int n, root;
} Run;
static V center_of(Json *pts) {
    V mid = {0};
    EACH (pts, i)
        mid = add(mid, xy(at(pts, i)));
    return mul(mid, 1. / fmax(1, count(pts)));
}
static V centroid_of(Footprint fp) {
    V mean = {0};
    for (int i = 0; i < fp.n; i++)
        mean = add(mean, fp.pt[i]);
    return mul(mean, 1. / fp.n);
}
static Json *loop_of(Footprint fp) {
    Json *ring = node(ARRAY);
    for (int i = 0; i < fp.n; i++)
        push(ring, point(fp.pt[i]));
    return ring;
}
static bool same_level(Json *a, Json *b) {
    return is(a, "levelId", text(b, "levelId"));
}
static bool bridge_item(Json *o) {
    const char *key = text(o, "catalogId");
    if (cabinet_type(o) || num(o, "height") > 36)
        return false;
    const char *ids[] = {"dishwasher", "under-counter", "undercounter", "wine",
                         "beverage",   "compactor",     "ice-maker"};
    for (int j = 0; j < COUNT(ids); j++)
        if (strstr(key, ids[j]))
            return true;
    return false;
}
static bool custom_above(Json *p, Cabinet c) {
    Json *list = get(p, "countertops");
    V center = centroid_of(cabinet_outline(c, false));
    EACH (list, i) {
        Json *o = at(list, i);
        if (!flag(o, "hole") && same_level(o, c.owner) && in_outline(get(o, "pts"), center))
            return true;
    }
    return false;
}
static void add_unit(Run *r, Cabinet c, Footprint fp, bool bridge, bool filler) {
    if (r->n >= TOP_CAP) {
        r->k->limited = true;
        return;
    }
    if (r->n % 16 == 0)
        r->parts = resize(r->parts, sizeof(Unit) * ((size_t)r->n + 16));
    Unit *u = &r->parts[r->n];
    *u = (Unit){.c = c,
                .fp = fp,
                .root = r->n,
                .bridge = bridge,
                .filler = filler,
                .bottom = c.z + c.height,
                .thickness = c.thick,
                .material = bridge ? "" : cabinet_material(r->plan, c.owner, "countertop")};
    for (int i = 0; i < fp.n; i++)
        include(&u->box, fp.pt[i]);
    r->n++;
}
static Bounds local_box(Cabinet a, const V *pts, int n) {
    Bounds box = {0};
    for (int j = 0; j < n; j++) {
        V offset = sub(pts[j], a.center);
        include(&box, v(dot(offset, a.u), dot(offset, a.d)));
    }
    return box;
}
bool filler_box(Cabinet c) {
    return c.kind && !c.island && !SAME(c.type, "corner") && !SAME(c.type, "wall-corner") &&
           !SAME(c.type, "shelf-end") && !SAME(c.type, "end") && !SAME(c.type, "shelf") &&
           !SAME(c.type, "partition") && !flag(c.props, "noAutoFillers");
}
static bool fits_gap(Run *r, Cabinet a, Json *other, double left, double right, double back, double front) {
    if (right - left < .01 || right - left > 3.001 || front - back <= 1)
        return false;
    Json *list = get(r->plan, "objects");
    EACH (list, i) {
        Json *o = at(list, i);
        if (o == a.owner || o == other || !same_level(o, a.owner))
            continue;
        double low = num(o, "elevation"), high = low + num(o, "height");
        if (fmin(high, a.z + a.height) - fmax(low, a.z) <= 1)
            continue;
        Footprint fp = cabinet_outline(cabinet(r->plan, o), false);
        Bounds b = local_box(a, fp.pt, fp.n);
        if (fmin(right, b.hi.x) - fmax(left, b.lo.x) > .05 && fmin(front, b.hi.y) - fmax(back, b.lo.y) > .05)
            return false;
    }
    return true;
}
static void filler_between(Run *r, Cabinet c, Json *other, double l, double h, double y0, double y1) {
    Kitchen *k = r->k;
    if (k->nf >= TOP_CAP) {
        k->limited = true;
        return;
    }
    if (!fits_gap(r, c, other, l, h, y0, y1))
        return;
    Footprint fp = {.n = 4, .edge = {CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_SIDE}};
    V pts[] = {cabinet_xy(c, l, y0), cabinet_xy(c, h, y0), cabinet_xy(c, h, y1), cabinet_xy(c, l, y1)};
    V mid = mul(add(pts[0], pts[2]), .5);
    for (int i = 0; i < k->nf; i++) {
        Filler f = k->fill[i];
        if (dist(mid, mul(add(f.pts[0], f.pts[2]), .5)) < .05 && fabs(num(f.owner, "elevation") - c.z) < .1)
            return;
    }
    if (k->nf % 16 == 0)
        k->fill = resize(k->fill, sizeof(Filler) * ((size_t)k->nf + 16));
    Filler *fill = &k->fill[k->nf++];
    *fill = (Filler){.owner = c.owner, .other = other, .width = h - l, .depth = y1 - y0};
    for (int i = 0; i < 4; i++) {
        fill->pts[i] = pts[i];
        fp.pt[i] = pts[cross(c.u, c.d) < 0 ? (i ^ 1) : i];
    }
    if (c.top && !custom_above(r->plan, c))
        add_unit(r, c, fp, false, true);
}
static void find_fillers(Run *r, Cabinet c) {
    if (!filler_box(c))
        return;
    double w = c.width * .5, d = c.depth * .5;
    Json *p = r->plan, *objects = get(p, "objects"), *walls = get(p, "walls");
    EACH (objects, j) {
        Json *o = at(objects, j);
        if (o == c.owner || !same_level(o, c.owner) || !cabinet_type(o))
            continue;
        Cabinet b = cabinet(p, o);
        if (!filler_box(b) || b.wall != c.wall || fabs(c.z - b.z) > .1 || fabs(c.height - b.height) > .1)
            continue;
        Footprint fp = cabinet_outline(b, false);
        Bounds limits = local_box(c, fp.pt, fp.n);
        double align = dot(c.d, b.d);
        if (align > .9999 && fabs(limits.hi.y - d) <= .5) {
            filler_between(r, c, o, w, limits.lo.x, fmax(-d, limits.lo.y), fmin(d, limits.hi.y));
            filler_between(r, c, o, limits.hi.x, -w, fmax(-d, limits.lo.y), fmin(d, limits.hi.y));
        } else if (fabs(align) < .0001 && fmin(d, limits.hi.y) - fmax(-d, limits.lo.y) > 1) {
            if (dot(b.d, c.u) > 0)
                filler_between(r, c, o, limits.hi.x, -w, -d, d);
            else
                filler_between(r, c, o, w, limits.lo.x, -d, d);
        }
    }
    double gap[] = {INFINITY, INFINITY};
    EACH (walls, i) {
        Json *wall = at(walls, i);
        if (!same_level(wall, c.owner) || is(wall, "kind", "divider"))
            continue;
        V q[4];
        outline(walls, wall, q);
        Bounds b = local_box(c, q, 4);
        if (fmin(d, b.hi.y) - fmax(-d, b.lo.y) <= 1)
            continue;
        double x[] = {-w - b.hi.x, b.lo.x - w};
        for (int k = 0; k < 2; k++)
            if (x[k] > .001 && x[k] <= 3.001)
                gap[k] = fmin(gap[k], x[k]);
    }
    if (isfinite(gap[0]))
        filler_between(r, c, NULL, -w - gap[0], -w, -d, d);
    if (isfinite(gap[1]))
        filler_between(r, c, NULL, w, w + gap[1], -d, d);
}
static int group_of(Unit *parts, int index) {
    while (parts[index].root != index) {
        parts[index].root = parts[parts[index].root].root;
        index = parts[index].root;
    }
    return index;
}
static bool shared_edge(Unit *a, Unit *b) {
    if ((a->bridge || a->filler) && (b->bridge || b->filler))
        return false;
    if (a->bridge || b->bridge) {
        if ((a->bridge ? a : b)->bottom > (a->bridge ? b : a)->bottom + .5)
            return false;
    } else if (fabs(a->bottom - b->bottom) >= .1 || fabs(a->thickness - b->thickness) >= .01 ||
               !SAME(a->material, b->material))
        return false;
    if (a->box.hi.x < b->box.lo.x - .001 || b->box.hi.x < a->box.lo.x - .001 ||
        a->box.hi.y < b->box.lo.y - .001 || b->box.hi.y < a->box.lo.y - .001)
        return false;
    bool match = false;
    for (int i = 0; i < a->fp.n; i++) {
        V x = a->fp.pt[i], d = sub(a->fp.pt[(i + 1) % a->fp.n], x), u = unit(d);
        for (int j = 0; j < b->fp.n; j++) {
            V q = sub(b->fp.pt[j], x), t = sub(b->fp.pt[(j + 1) % b->fp.n], x);
            if (fabs(cross(q, u)) > .001 || fabs(cross(t, u)) > .001)
                continue;
            double overlap = fmin(length(d), dot(q, u)) - fmax(0, dot(t, u));
            if (overlap >= .5) {
                a->shared |= 1u << i;
                b->shared |= 1u << j;
            }
            if (overlap >= .999)
                match = true;
        }
    }
    return match;
}
static int by_position(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
static void add_splash_piece(Kitchen *k, Splash s) {
    if (k->ns >= SPLASH_CAP) {
        k->limited = true;
        return;
    }
    if (k->ns) {
        Splash *last = k->splash + k->ns - 1;
        if (last->owner == s.owner && dist(last->b, s.a) < .001 && dot(last->n, s.n) > .9999 &&
            fabs(last->top - s.top) < 1e-5 && fabs(last->bottom - s.bottom) < 1e-5 &&
            SAME(last->material, s.material)) {
            last->b = s.b;
            return;
        }
    }
    if (k->ns % 16 == 0)
        k->splash = resize(k->splash, ((size_t)k->ns + 16) * sizeof(Splash));
    k->splash[k->ns++] = s;
}
static void split_splash(Run *r, Counter *counter, Edge edge, V a, V b) {
    Json *p = r->plan, *o = edge.owner, *list[] = {get(p, "objects"), get(p, "openings")};
    const char *type = str(cabinet_setting(p, o, "backsplash"));
    double len = dist(a, b), z = counter->bottom + counter->thickness;
    if (len < .5 || SAME(type, "none"))
        return;
    bool full = SAME(type, "full");
    Json *height = cabinet_setting(p, o, "backsplashHeight");
    double h = full ? 18 : clamp(height ? height->number : 4, .25, 120);
    V u = unit(sub(b, a));
    typedef struct {
        double lo, hi, height;
        bool replace;
    } Span;
    int capacity = count(list[0]) + count(list[1]) + 1;
    Span *spans = resize(NULL, sizeof *spans * (size_t)capacity);
    double *cuts = resize(NULL, sizeof(double) * (size_t)capacity * 2);
    int n = 0;
    cuts[0] = 0;
    cuts[1] = len;
    for (int k = 0; k < 2; k++)
        EACH (list[k], i) {
            Json *obj = at(list[k], i);
            double low, high, stop;
            if (k == 0) {
                if (!same_level(obj, o) || !is(cabinet_type(obj), "family", "wall"))
                    continue;
                Footprint fp = cabinet_outline(cabinet(p, obj), false);
                Bounds q = local_box((Cabinet){.center = a, .u = u, .d = mul(edge.n, -1)}, fp.pt, fp.n);
                if (q.lo.y > 3 || q.hi.y < -1)
                    continue;
                low = q.lo.x;
                high = q.hi.x;
                stop = num(obj, "elevation") - z;
                if (stop <= .5)
                    continue;
            } else {
                if (!edge.wall || !is(obj, "wallId", id(edge.wall)))
                    continue;
                double mid = dot(sub(along(edge.wall, num(obj, "offset")), a), u);
                low = mid - num(obj, "width") * .5;
                high = mid + num(obj, "width") * .5;
                if (num(obj, "sill") + num(obj, "height") < z)
                    continue;
                stop = fmax(0, num(obj, "sill") - z - .25);
            }
            low = fmax(0, low);
            high = fmin(len, high);
            if (high - low < .5)
                continue;
            spans[n++] = (Span){low, high, stop, k == 0 && full};
            cuts[n * 2] = low;
            cuts[n * 2 + 1] = high;
        }
    qsort(cuts, (size_t)n * 2 + 2, sizeof(double), by_position);
    for (int i = 1; i < 2 * n + 2; i++) {
        double t0 = cuts[i - 1], t1 = cuts[i], mid = (t0 + t1) * .5;
        if (t1 - t0 < .05)
            continue;
        double replacement = INFINITY, cap = INFINITY;
        for (int j = 0; j < n; j++)
            if (mid >= spans[j].lo && mid <= spans[j].hi) {
                if (spans[j].replace)
                    replacement = fmin(replacement, spans[j].height);
                else
                    cap = fmin(cap, spans[j].height);
            }
        double top = fmin(isfinite(replacement) ? replacement : h, cap);
        if (top >= .25)
            add_splash_piece(r->k, (Splash){add(a, mul(u, t0)), add(a, mul(u, t1)), edge.n, z, z + top, .75,
                                            counter->owner, cabinet_material(p, o, "backsplash")});
    }
    free(cuts);
    free(spans);
}

/* Keep the cabinet owning each piece when a polygon union removes collinear points. */
static double ray_distance(V start, V dir, const V *q, int n) {
    double nearest = INFINITY;
    for (int i = 0; i < n; i++) {
        V a = sub(q[i], start), u = sub(q[(i + 1) % n], q[i]);
        double den = cross(dir, u);
        if (fabs(den) < 1e-8)
            continue;
        double gap = cross(a, u) / den, t = cross(a, dir) / den;
        if (t >= -.0001 && t <= 1.0001 && gap >= -.05)
            nearest = fmin(nearest, fmax(0, gap));
    }
    return nearest;
}
static bool in_group(Run *r, Json *o) {
    for (int j = 0; j < r->n; j++)
        if (r->parts[j].root == r->root && r->parts[j].c.owner == o)
            return true;
    return false;
}
static Edge decorate(Run *r, Counter *top, V a, V b) {
    V u = unit(sub(b, a)), n = mul(perp(u), -1), mid = mul(add(a, b), .5);
    Edge edge = {.a = a, .b = b, .u = u, .n = n, .owner = top->owner};
    int role = CAB_SIDE;
    double best = INFINITY;
    for (int j = 0; j < r->n; j++) {
        Unit *m = &r->parts[j];
        if (m->root != r->root)
            continue;
        for (int i = 0; i < m->fp.n; i++) {
            V x = m->fp.pt[i], y = m->fp.pt[(i + 1) % m->fp.n];
            double d = dist(mid, closest(mid, x, y));
            if (d < best) {
                edge.owner = m->bridge ? top->owner : m->c.owner;
                role = m->fp.edge[i];
                best = d;
            }
        }
    }
    if (role == CAB_CUT)
        return edge;
    Cabinet c = cabinet(r->plan, edge.owner);
    double x = dot(n, c.u), y = dot(n, c.d);
    const char *key = fabs(y) >= fabs(x) ? (y > 0 ? "front" : "back") : (x > 0 ? "right" : "left");
    edge.offset = clamp(number(get(c.props, "overhangSides"), key, c.overhang), 0, 120);
    edge.exposed = true;
    Json *walls = get(r->plan, "walls"), *list = get(r->plan, "objects");
    best = 3.0001;
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (!same_level(o, edge.owner) || is(o, "kind", "divider"))
            continue;
        V pts[4];
        outline(walls, o, pts);
        double t = ray_distance(mid, n, pts, 4);
        if (t >= best)
            continue;
        best = t;
        edge.wall = o;
        edge.offset = t;
        edge.splash = role != CAB_FRONT;
        edge.exposed = false;
    }
    EACH (list, i) {
        Json *o = at(list, i);
        if (!same_level(o, edge.owner) || in_group(r, o))
            continue;
        if (!cabinet_type(o) && !is_appliance(get(get(app.lib.data, "items"), text(o, "catalogId"))))
            continue;
        Cabinet other = cabinet(r->plan, o);
        if (other.z >= top->bottom + top->thickness || other.z + other.height + other.thick < top->bottom - .01)
            continue;
        Footprint f = cabinet_outline(other, false);
        double t = ray_distance(mid, n, f.pt, f.n);
        if (t >= best)
            continue;
        best = t;
        edge.wall = NULL;
        edge.offset = 0;
        edge.exposed = false;
        edge.splash =
            role == CAB_SIDE && other.kind && other.z + other.height > top->bottom + top->thickness + .01;
    }
    return edge;
}
static void contour_point(Json *pts, V q) {
    if (!count(pts) || dist(xy(at(pts, count(pts) - 1)), q) > .0001)
        push(pts, point(q));
}
static Json *overhang_loop(Run *r, Counter *top, Json *ring, bool outer) {
    Edge *edges = NULL;
    int n = 0;
    double *split = resize(NULL, sizeof *split * (16 * (size_t)r->n + 2));
    EACH (ring, k) {
        V a = xy(at(ring, k)), b = xy(at(ring, (k + 1) % count(ring))), u = unit(sub(b, a));
        double len = dist(a, b);
        if (len < .001)
            continue;
        split[0] = 0;
        split[1] = len;
        int size = 2;
        for (int j = 0; j < r->n; j++) {
            Unit *m = &r->parts[j];
            if (m->root != r->root)
                continue;
            for (int i = 0; i < m->fp.n; i++) {
                V v0 = sub(m->fp.pt[i], a);
                double t = dot(u, v0);
                if (fabs(cross(u, v0)) < .001 && t > .001 && t < len - .001)
                    split[size++] = t;
            }
        }
        qsort(split, (size_t)size, sizeof *split, by_position);
        for (int i = 1; i < size; i++) {
            if (split[i] - split[i - 1] < .0001)
                continue;
            if (n >= SPLASH_CAP) {
                r->k->limited = true;
                free(edges);
                free(split);
                return node(ARRAY);
            }
            if (n % 32 == 0)
                edges = resize(edges, sizeof *edges * ((size_t)n + 32));
            edges[n++] = decorate(r, top, add(a, mul(u, split[i - 1])), add(a, mul(u, split[i])));
        }
    }
    free(split);
    Json *pts = node(ARRAY);
    if (n < 3) {
        free(edges);
        return pts;
    }
    for (int i = 0; i < n; i++) {
        Edge *prev = edges + (i + n - 1) % n, *cur = edges + i;
        V p0 = add(cur->a, mul(prev->n, prev->offset)), p1 = add(cur->a, mul(cur->n, cur->offset));
        double den = cross(prev->u, cur->u);
        if (fabs(den) > 1e-6) {
            V meet = add(p0, mul(prev->u, cross(sub(p1, p0), cur->u) / den));
            if (dist(meet, cur->a) < 8 * fmax(1, prev->offset + cur->offset))
                p0 = p1 = meet;
        }
        prev->b = p0;
        cur->a = p1;
    }
    for (int i = 0; i < n; i++) {
        Edge *prev = edges + (i + n - 1) % n, *cur = edges + i;
        const char *style = str(cabinet_setting(r->plan, prev->owner, "counterCorner"));
        bool round_corner = SAME(style, "rounded");
        double turn = atan2(cross(prev->u, cur->u), dot(prev->u, cur->u));
        if (outer && prev->exposed && cur->exposed && turn > .001 && turn < PI - .001 &&
            dist(prev->b, cur->a) < .001 && (round_corner || SAME(style, "clipped"))) {
            Json *width = cabinet_setting(r->plan, prev->owner, "counterCornerWidth");
            double trim =
                clamp(width ? width->number : 2, 0, .49 * fmin(dist(prev->a, prev->b), dist(cur->a, cur->b)));
            V start = sub(prev->b, mul(prev->u, trim)), end = add(cur->a, mul(cur->u, trim));
            contour_point(pts, start);
            if (round_corner) {
                double radius = trim / tan(turn * .5);
                V center = sub(start, mul(prev->n, radius));
                for (int k = 1; k < 8; k++)
                    contour_point(pts, add(center, mul(rotate(prev->n, turn * k / 8), radius)));
            }
            contour_point(pts, end);
        } else {
            contour_point(pts, prev->b);
            contour_point(pts, cur->a);
        }
        if (outer && cur->splash)
            split_splash(r, top, *cur, cur->a, cur->b);
    }
    free(edges);
    /* Suppress straight seams, preserving changes in the individual overhangs. */
    for (int i = count(pts) - 1; i >= 0 && count(pts) > 3; i--) {
        V a = xy(at(pts, (i + count(pts) - 1) % count(pts))), b = xy(at(pts, i)),
          c = xy(at(pts, (i + 1) % count(pts)));
        if (dist(b, closest(b, a, c)) < .0001)
            remove_at(pts, i);
    }
    return pts;
}
static void basin_cuts(Counter *t, Cabinet c, bool custom) {
    Basin bowls[2];
    int n = cabinet_basins(c, bowls);
    for (int j = 0; j < n; j++) {
        Basin b = bowls[j];
        if ((b.apron && !custom) || b.vessel)
            continue;
        if (in_outline(t->outline, cabinet_xy(c, b.center.x, b.center.y))) {
            bool rim = !c.vanity && !b.apron &&
                       (n == 2 || is(c.props, "sink", "single") || is(c.props, "sink", "drop-in"));
            push(t->holes, basin_outline(c, b, b.cooktop ? -.5 : rim ? .25 : 0));
        }
    }
}
static void release_top(Counter *t) {
    free(t->waterfall);
    drop(t->members);
    drop(t->outline);
    drop(t->holes);
}
static void record_top(Run *r, Counter t) {
    Kitchen *k = r->k;
    if (k->n >= TOP_CAP) {
        k->limited = true;
        release_top(&t);
        return;
    }
    Json *objects = get(r->plan, "objects");
    EACH (objects, j) {
        Json *obj = at(objects, j), *h = get(obj, "host");
        if (!*id(h) || !same_level(obj, t.owner))
            continue;
        EACH (t.members, i)
            if (SAME(str(at(t.members, i)), id(h))) {
                Json *cut = counter_cutout(obj);
                bool fits = count(cut) >= 3;
                EACH (cut, x)
                    if (!in_outline(t.outline, xy(at(cut, x)))) {
                        fits = false;
                        break;
                    }
                if (fits)
                    push(t.holes, cut);
                else
                    drop(cut);
                break;
            }
    }
    t.area = fabs(polygon_signed_area(t.outline));
    if (count(t.outline) < 3 || t.area < .01) {
        release_top(&t);
        return;
    }
    Json *tops = get(r->plan, "countertops");
    if (!cabinet_type(t.owner))
        EACH (tops, i) {
            Json *o = at(tops, i), *pts = get(o, "pts");
            if (same_level(t.owner, o) && flag(o, "hole") && count(pts) >= 3 &&
                in_outline(t.outline, center_of(pts)))
                push(t.holes, copy(pts));
        }
    if (count(t.holes) > 0)
        t.area = sheet_area(t.outline, t.holes);
    t.area = fmax(0, t.area);
    Json *edges = get(t.owner, "waterfall");
    if (count(edges))
        t.waterfall = edge_flags(edges, count(t.outline));
    if (k->n % 16 == 0)
        k->tops = resize(k->tops, sizeof(Counter) * ((size_t)k->n + 16));
    k->tops[k->n++] = t;
}
static void grouped_top(Run *r) {
    Json *raw = node(ARRAY), *ids = node(ARRAY);
    Unit *first = NULL;
    for (int i = 0; i < r->n; i++) {
        Unit *u = r->parts + i;
        if (u->root != r->root)
            continue;
        push(raw, loop_of(u->fp));
        if (u->bridge || u->filler)
            continue;
        if (!first)
            first = u;
        push(ids, string_value(id(u->c.owner)));
    }
    if (!first) {
        drop(raw);
        drop(ids);
        return;
    }
    int start = r->k->ncells;
    if (count(raw) > 1) {
        if (!r->k->cells)
            r->k->cells = resize(NULL, (size_t)r->n * sizeof(CounterCell));
        for (int i = 0; i < r->n; i++) {
            Unit *unit0 = r->parts + i;
            if (unit0->root != r->root || !unit0->shared)
                continue;
            CounterCell *cell = r->k->cells + r->k->ncells++;
            cell->n = 0;
            cell->owner = unit0->c.owner;
            Footprint *fp = &unit0->fp;
            for (int j = 0; j < fp->n; j++) {
                if (!(unit0->shared & (1u << j)))
                    continue;
                V a = fp->pt[j], b = fp->pt[(j + 1) % fp->n];
                V normal = perp(unit(sub(b, a)));
                cell->normal[cell->n] = normal;
                cell->plane[cell->n++] = dot(a, normal);
            }
        }
    }
    Json *loops = count(raw) > 1 ? shape_boolean(raw, NULL, SHAPE_UNION) : NULL;
    if (!loops) {
        if (count(raw) > 1)
            r->k->limited = true;
        loops = raw;
    } else
        drop(raw);
    EACH (loops, i) {
        Json *ring = at(loops, i);
        if (polygon_signed_area(ring) <= .01)
            continue;
        Counter t = {.owner = first->c.owner,
                     .cells = r->k->cells ? r->k->cells + start : NULL,
                     .ncells = r->k->ncells - start,
                     .bottom = first->bottom,
                     .thickness = first->thickness,
                     .material = first->material,
                     .members = copy(ids),
                     .holes = node(ARRAY),
                     .edge = str(cabinet_setting(r->plan, first->c.owner, "counterEdge"))};
        t.outline = overhang_loop(r, &t, ring, true);
        EACH (loops, j) {
            Json *hole = at(loops, j);
            if (polygon_signed_area(hole) < 0 && in_outline(t.outline, xy(at(hole, 0))))
                push(t.holes, overhang_loop(r, &t, hole, false));
        }
        for (int j = 0; j < r->n; j++) {
            Unit *u = r->parts + j;
            if (u->root == r->root && !u->filler && !u->bridge)
                basin_cuts(&t, u->c, false);
        }
        record_top(r, t);
    }
    drop(loops);
    drop(ids);
}

static double default_size(Json *p, const char *family, const char *key) {
    return number(get(get(settings(p), "cabinets"), family), key,
                  num(get(property(app.lib.data, "cabinets.family"), family), key));
}
static void manual_tops(Run *r) {
    Json *p = r->plan, *objects = get(p, "objects"), *tops = get(p, "countertops"),
         *splashes = get(p, "backsplashes");
    EACH (tops, i) {
        Json *o = at(tops, i);
        if (flag(o, "hole") || !is(o, "levelId", id(r->level)) || count(get(o, "pts")) < 3)
            continue;
        Counter t = {.owner = o,
                     .outline = copy(get(o, "pts")),
                     .holes = node(ARRAY),
                     .members = node(ARRAY),
                     .material = text(o, "material"),
                     .edge = text(o, "edge")};
        Cabinet highest = {0};
        EACH (objects, j) {
            Json *obj = at(objects, j);
            if (!same_level(obj, o) || !cabinet_type(obj))
                continue;
            Cabinet c = cabinet(p, obj);
            if (!c.top || !in_outline(t.outline, centroid_of(cabinet_outline(c, false))))
                continue;
            push(t.members, string_value(id(obj)));
            if (!highest.kind || c.z + c.height > highest.z + highest.height)
                highest = c;
            basin_cuts(&t, c, true);
        }
        t.bottom =
            number(o, "bottom", highest.kind ? highest.z + highest.height : default_size(p, "base", "height"));
        t.thickness = clamp(
            number(o, "thickness", highest.kind ? highest.thick : default_size(p, "base", "counterThickness")),
            .25, 120);
        if (!*t.material)
            t.material = cabinet_material(p, highest.kind ? highest.owner : o, "countertop");
        if (!*t.edge)
            t.edge = str(cabinet_setting(p, o, "counterEdge"));
        if (*surface_override(p, o, "countertop"))
            t.material = surface_override(p, o, "countertop");
        record_top(r, t);
    }
    EACH (splashes, i) {
        Json *o = at(splashes, i);
        if (!is(o, "levelId", id(r->level)) || length(vec(o)) < .1 || num(o, "top") <= num(o, "bottom"))
            continue;
        const char *name = text(o, "material");
        if (!*name)
            name = cabinet_material(p, o, "backsplash");
        if (*surface_override(p, o, "backsplash"))
            name = surface_override(p, o, "backsplash");
        add_splash_piece(r->k, (Splash){pt(o, "a"), pt(o, "b"), mul(unit(pt(o, "n")), -1), num(o, "bottom"),
                                        num(o, "top"), clamp(number(o, "thickness", .75), .05, 24), o, name});
    }
}
Kitchen counter_runs(Json *p, Json *level) {
    Kitchen k = {0};
    Json *objects = get(p, "objects");
    Run r = {.plan = p, .level = level, .k = &k};
    bool fillers = option(get(settings(p), "cabinets"), "autoFillers", true);
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!is(o, "levelId", id(level)))
            continue;
        bool bridge = bridge_item(o);
        if (!bridge && !cabinet_type(o))
            continue;
        Cabinet c = cabinet(p, o);
        if ((c.top || bridge) && !custom_above(p, c))
            add_unit(&r, c, cabinet_outline(c, true), bridge, false);
        if (fillers && c.kind)
            find_fillers(&r, c);
        if (r.n >= TOP_CAP) {
            k.limited = true;
            break;
        }
    }
    /* Join units with matching heights and finishes before bridging appliances.
       A dishwasher may span the gap, but cannot join two different slabs. */
    for (int pass = 0; pass < 2; pass++)
        for (int i = 0; i < r.n; i++)
            for (int j = 0; j < i; j++) {
                Unit *a = r.parts + i, *b = r.parts + j;
                if ((int)(a->bridge || b->bridge) != pass || !shared_edge(a, b))
                    continue;
                int x = group_of(r.parts, i), y = group_of(r.parts, j);
                if (x == y)
                    continue;
                Unit *left = r.parts + x, *right = r.parts + y;
                if (!left->bridge && !right->bridge &&
                    (fabs(left->bottom - right->bottom) > .1 ||
                     fabs(left->thickness - right->thickness) > .01 || !SAME(left->material, right->material)))
                    continue;
                if (right->bridge)
                    right->root = x;
                else
                    left->root = y;
            }
    for (int i = 0; i < r.n; i++)
        r.parts[i].root = group_of(r.parts, i);
    for (int i = 0; i < r.n; i++)
        if (r.parts[i].root == i && !r.parts[i].bridge) {
            r.root = i;
            grouped_top(&r);
        }
    free(r.parts);
    manual_tops(&r);
    return k;
}
void free_kitchen(Kitchen *kit) {
    for (int i = 0; i < kit->n; i++)
        release_top(kit->tops + i);
    free(kit->tops);
    free(kit->splash);
    free(kit->fill);
    free(kit->cells);
    *kit = (Kitchen){0};
}
Json *add_counter(Json *p, Json *level, Json *ring, bool hole) {
    if (count(ring) < 3 || !level || fabs(polygon_signed_area(ring)) < .5)
        return NULL;
    if (hole) {
        bool found = false;
        Json *a = get(p, "countertops");
        EACH (a, i) {
            Json *o = at(a, i);
            if (is(o, "levelId", id(level)) && !flag(o, "hole") && in_outline(get(o, "pts"), center_of(ring))) {
                found = true;
                break;
            }
        }
        if (!found)
            return NULL;
    }
    Json *pts = copy(ring);
    if (!normalize_outline(pts)) {
        drop(pts);
        return NULL;
    }
    Json *o = create(p, "countertops", id(level));
    put(o, "pts", pts);
    if (hole)
        setbool(o, "hole", true);
    return o;
}
Json *add_splash(Json *p, Json *level, V a, V b) {
    Json *walls = get(p, "walls"), *best = NULL;
    V n = {0}, u = {0};
    double d = 30.001;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", id(level)) || is(w, "kind", "divider") || length(vec(w)) < 1)
            continue;
        V q = sub(a, closest(a, pt(w, "a"), pt(w, "b")));
        double gap = length(q) - num(w, "thickness") * .5;
        if (gap < d) {
            best = w;
            u = unit(vec(w));
            n = mul(perp(u), cross(u, q) < 0 ? -1 : 1);
            d = gap;
        }
    }
    if (!best)
        return NULL;
    V start = add(pt(best, "a"), mul(n, num(best, "thickness") * .5));
    double t0 = dot(sub(a, start), u), t1 = dot(sub(b, start), u);
    if (fabs(t0 - t1) < 1) {
        t0 -= 12;
        t1 = t0 + 24;
    }
    double lo = fmax(0, round(fmin(t0, t1))), hi = fmin(length(vec(best)), round(fmax(t0, t1)));
    if (hi - lo < 1)
        return NULL;
    Json *o = create(p, "backsplashes", id(level));
    setpt(o, "a", add(start, mul(u, lo)));
    setpt(o, "b", add(start, mul(u, hi)));
    setpt(o, "n", n);
    setstr(o, "wallId", id(best));
    double z = default_size(p, "base", "height") + default_size(p, "base", "counterThickness");
    setnum(o, "bottom", z);
    setnum(o, "top", fmax(z + 4, default_size(p, "wall", "bottom")));
    setnum(o, "thickness", .75);
    return o;
}
bool custom_counter_draw(V a, V b) {
    int cmd = app.variant;
    Json *o = NULL;
    if (cmd == SPLASH_DRAW)
        o = add_splash(plan(), floor_data(), a, b);
    else if (cmd == COUNTER_DRAW || cmd == COUNTER_HOLE) {
        if (dist(a, b) < 1) {
            b = add(a, v(12, 12));
            a = sub(a, v(12, 12));
        }
        if (fabs(a.x - b.x) < 1 || fabs(a.y - b.y) < 1)
            return true;
        Json *ring = node(ARRAY);
        push(ring, point(a));
        push(ring, point(v(b.x, a.y)));
        push(ring, point(b));
        push(ring, point(v(a.x, b.y)));
        o = add_counter(plan(), floor_data(), ring, cmd == COUNTER_HOLE);
        drop(ring);
    } else
        return false;
    if (o) {
        select_one(o);
        changed(true);
    } else
        notice(cmd == SPLASH_DRAW ? L"Draw along the face of a wall."
                                  : L"Draw a hole inside a custom countertop.");
    return true;
}
static bool contains_member(Counter *t, Json *o) {
    EACH (t->members, i)
        if (SAME(str(at(t->members, i)), id(o)))
            return true;
    return false;
}
static int convert_floor_counters(Json *level, Json *members) {
    Kitchen k = counter_runs(plan(), level);
    int n = 0;
    for (int i = 0; i < k.n; i++) {
        Counter *t = &k.tops[i];
        if (!cabinet_type(t->owner))
            continue;
        bool match = false;
        EACH (t->members, j)
            if (get(members, str(at(t->members, j)))) {
                match = true;
                break;
            }
        if (!match)
            continue;
        Json *o = add_counter(plan(), level, t->outline, false);
        if (!o)
            continue;
        setstr(o, "material", t->material);
        setnum(o, "bottom", t->bottom);
        setnum(o, "thickness", t->thickness);
        if (*t->edge)
            setstr(o, "edge", t->edge);
        n++;
    }
    free_kitchen(&k);
    return n;
}
int counter_from_selection(void) {
    Json *p = plan(), *levels = get(p, "levels");
    Json *floors = node(OBJECT), *members = node(OBJECT);
    int n = 0;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        if (!cabinet(p, o).top || item_locked(o))
            goto finish;
        setbool(floors, text(o, "levelId"), true);
        setbool(members, id(o), true);
    }
    EACH (levels, i) {
        Json *level = at(levels, i);
        if (get(floors, id(level)))
            n += convert_floor_counters(level, members);
    }
    if (n) {
        Json *tops = get(p, "countertops");
        select_one(NULL);
        for (int i = count(tops) - n; i < count(tops); i++)
            if (!toggle_selection(at(tops, i)))
                break;
    }
finish:
    drop(floors);
    drop(members);
    return n;
}
bool change_counter_finish(Json *p, Json *o, const char *slot, const char *name) {
    Json *level = find_id(get(p, "levels"), text(o, "levelId"));
    Kitchen k = counter_runs(p, level);
    Json *m = ensure(p, "materials", OBJECT);
    bool changed_any = false;
    for (int j = 0; j < k.n; j++) {
        Counter *t = k.tops + j;
        if (!cabinet_type(t->owner) || !contains_member(t, o))
            continue;
        EACH (t->members, i) {
            char key[768];
            int len = snprintf(key, sizeof key, "%s:%s", str(at(t->members, i)), slot);
            if (len < 0 || len >= COUNT(key))
                continue;
            if (name && !is(m, key, name)) {
                setstr(m, key, name);
                changed_any = true;
            } else if (!name && get(m, key)) {
                unset(m, key);
                changed_any = true;
            }
        }
    }
    free_kitchen(&k);
    return changed_any;
}

bool custom_counter_spec(Json *o) {
    const char *group = entity_group(plan(), o);
    bool splash = SAME(group, "backsplashes");
    if (!splash && !SAME(group, "countertops"))
        return false;
    Json *mats = finish_choices(NULL, NULL), *values = node(OBJECT), *defaults = copy(o);
    Setting *fields = resize(NULL, ((size_t)count(get(o, "pts")) + 12) * sizeof *fields);
    int n = 0;
    char (*paths)[32] = NULL;
    wchar_t(*labels)[64] = NULL;
    bool *waterfall = NULL;
    if (!splash) {
        fields[n++] = (Setting){L"Countertop", "label", L"Label", LABEL};
        if (!flag(o, "hole")) {
            Kitchen k = counter_runs(plan(), floor_data());
            for (int i = 0; i < k.n; i++)
                if (k.tops[i].owner == o) {
                    Counter t = k.tops[i];
                    setnum(defaults, "bottom", t.bottom);
                    setnum(defaults, "thickness", t.thickness);
                    setstr(defaults, "material", t.material);
                    setstr(defaults, "edge", t.edge);
                }
            free_kitchen(&k);
            fields[n++] = (Setting){L"Countertop", "bottom", L"Bottom above floor", DISTANCE, 34.5, -600, 6000};
            fields[n++] = (Setting){L"Countertop", "thickness", L"Thickness", POSITIVE, 1.5, .25, 120};
            fields[n++] = (Setting){L"Countertop",
                                    "edge",
                                    L"Edge profile",
                                    CHOICE,
                                    0,
                                    0,
                                    0,
                                    "square=Square|eased=Eased|bevel=Beveled|bullnose=Bullnose"};
            fields[n++] = (Setting){L"Countertop", "material", L"Material", CHOICE, 0, 0, 0, NULL, mats};
            fields[n++] = (Setting){L"Countertop", "inherit", L"Use cabinet height and thickness", CHECK_BOX};
            Json *pts = get(o, "pts"), *wf = get(o, "waterfall");
            int size = count(pts);
            if (size > 0 && size <= 2048) {
                paths = resize(NULL, (size_t)size * sizeof *paths);
                labels = resize(NULL, (size_t)size * sizeof *labels);
                waterfall = edge_flags(wf, size);
                EACH (pts, i) {
                    snprintf(paths[i], 32, "edge%d", i);
                    V a = xy(at(pts, i)), b = xy(at(pts, (i + 1) % size));
                    swprintf(labels[i], 64, L"Edge %d (%.2f in)", i + 1, dist(a, b));
                    fields[n++] = (Setting){L"Waterfall ends", paths[i], labels[i], CHECK_BOX, waterfall[i]};
                }
            }
        }
    } else {
        fields[n++] = (Setting){L"Backsplash", "bottom", L"Bottom above floor", DISTANCE, 36, -600, 6000};
        fields[n++] = (Setting){L"Backsplash", "top", L"Top above floor", DISTANCE, 54, -600, 6000};
        fields[n++] = (Setting){L"Backsplash", "thickness", L"Thickness", POSITIVE, .75, .05, 24};
        fields[n++] = (Setting){L"Backsplash", "material", L"Material", CHOICE, 0, 0, 0, NULL, mats};
        if (!*text(defaults, "material"))
            setstr(defaults, "material", cabinet_material(plan(), o, "backsplash"));
    }
    Inspector ui = {.title = splash            ? L"Custom Backsplash"
                             : flag(o, "hole") ? L"Custom Counter Hole"
                                               : L"Custom Countertop",
                    .target = values,
                    .fields = fields,
                    .count = n,
                    .defaults = defaults};
    if (inspect_settings(&ui)) {
        if (splash && number(values, "top", num(o, "top")) <= number(values, "bottom", num(o, "bottom")))
            notice(L"The top of the panel must be above its bottom.");
        else {
            if (paths) {
                Json *wf = node(ARRAY);
                EACH (get(o, "pts"), i) {
                    if (option(values, paths[i], waterfall[i]))
                        push_number(wf, i);
                    unset(values, paths[i]);
                }
                if (count(wf))
                    put(o, "waterfall", wf);
                else {
                    drop(wf);
                    unset(o, "waterfall");
                }
            }
            if (get(values, "material")) {
                char slot[768];
                snprintf(slot, sizeof slot, "%s:%s", id(o), splash ? "backsplash" : "countertop");
                unset(get(plan(), "materials"), slot);
            }
            bool inherit = flag(values, "inherit");
            unset(values, "inherit");
            merge_fields(o, values);
            if (inherit) {
                unset(o, "bottom");
                unset(o, "thickness");
            }
            changed(true);
        }
    }
    free(fields);
    free(waterfall);
    free(paths);
    free(labels);
    release_finish_choices(mats);
    drop(values);
    drop(defaults);
    return true;
}
