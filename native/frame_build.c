#include "desktop.h"

static const V3 up = {0, 1, 0};
static V3 here3(V p, double y) {
    return (V3){p.x, y, p.y};
}
static V flat(V3 p) {
    return v(p.x, p.z);
}
static V interpolate(V a, V b, double t) {
    return add(a, mul(sub(b, a), t));
}
static V position2(V u, V n, double s, double t) {
    return add(mul(u, s), mul(n, t));
}
static int compare_frame_d(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
static int sort_offsets(double *v0, int n) {
    qsort(v0, (size_t)n, sizeof(double), compare_frame_d);
    int k = 0;
    for (int i = 0; i < n; i++)
        if (!k || v0[i] - v0[k - 1] > .01)
            v0[k++] = v0[i];
    return k;
}
static Timber board(Json *level, Json *parent, int group, const char *role, const Lumber *size, V a, V b,
                    double za, double zb) {
    V delta = sub(b, a), u = unit(delta);
    double rise = zb - za;
    V3 normal = normalized((V3){-u.x * rise, length(delta), -u.y * rise});
    return (Timber){.a = here3(a, za),
                    .b = here3(b, zb),
                    .width = size->width,
                    .depth = size->depth,
                    .level = level,
                    .axis = normal,
                    .parent = parent,
                    .role = role,
                    .size = size->size,
                    .group = group,
                    .plumb = fabs(rise) > .05};
}
static bool structural_fill(Json *layer) {
    const char *mat = text(layer, "material");
    return strstr(mat, "concrete") || strstr(mat, "cmu") || strstr(mat, "brick") || strstr(mat, "block") ||
           strstr(mat, "glass") || strstr(mat, "stone") || strstr(mat, "masonry");
}
bool framed_wall(Json *p, Json *w) {
    if (!w || num(w, "thickness") < 2.5 ||
        (*text(w, "kind") && !is(w, "kind", "wall") && !is(w, "kind", "half")))
        return false;
    Json *type = find_id(get(p, "wallTypes"), text(w, "typeId"));
    if (!type)
        return !is(w, "typeId", "glass-wall");
    if (is(type, "use", "foundation") || is(type, "use", "railing"))
        return false;
    Json *layers = get(type, "layers");
    EACH (layers, i)
        if (is(at(layers, i), "role", "framing"))
            return true;
    Json *main0 = at(layers, (int)clamp(num(type, "main"), 0, count(layers) - 1));
    return main0 && !structural_fill(main0);
}
typedef struct {
    Json *w, *level;
    V a, u, n;
    double length, offset, spacing, base;
    bool exterior;
    const Lumber *size;
    Profiles top;
} Strip;
static Strip wall_strip(Json *p, Json *level, Json *w, bool exterior) {
    Json *s = settings(p), *type = find_id(get(p, "wallTypes"), text(w, "typeId")),
         *layers = get(type, "layers");
    const char *size = text(s, exterior ? "exteriorStudSize" : "interiorStudSize");
    if (!*size || SAME(size, "auto"))
        size = num(w, "thickness") >= 5.99999 ? "2x6" : "2x4";
    V u = unit(vec(w));
    double offset = 0, spacing = number(s, "studSpacing", 16);
    if (count(layers)) {
        int k = (int)clamp(num(type, "main"), 0, count(layers) - 1);
        EACH (layers, i)
            if (is(at(layers, i), "role", "framing")) {
                k = i;
                break;
            }
        Json *main0 = at(layers, k);
        double diff = 0, th = num(main0, "thickness");
        EACH (layers, j)
            if (j != k)
                diff += (j < k ? -1 : 1) * num(at(layers, j), "thickness");
        offset = diff * .5 * (flag(w, "reverseLayers") ? -1 : 1);
        size = text(main0, "stud");
        if (!*size || !SAME(lumber(size)->size, size) || size[0] == 'I')
            size = th >= 5 ? "2x6" : th >= 3 ? "2x4" : "2x3";
        if (num(main0, "spacing") >= 4)
            spacing = num(main0, "spacing");
    }
    return (Strip){w,
                   level,
                   pt(w, "a"),
                   u,
                   perp(u),
                   length(vec(w)),
                   offset,
                   clamp(spacing, 4, 96),
                   num(level, "elevation"),
                   exterior,
                   lumber(size)};
}
static V strip_at(Strip strip, double x, double off) {
    return add(add(strip.a, mul(strip.u, x)), mul(strip.n, strip.offset + off));
}
typedef enum { BUTT_END, LONG_END, INLINE_END, TEE_END } StudEnd;
typedef struct {
    double x, stem;
    StudEnd type;
} Joint;
static Joint joint_at(Strip *all, int count0, int mine, double x, int sign) {
    Strip own = all[mine];
    V p = add(own.a, mul(own.u, x));
    double stem = 0, longest = x, nearest = x;
    bool continuation = x > .01 && x < own.length - .01, through = true;
    V arms[32];
    int count_arms = 0;
    for (int j = 0; j < count0; j++) {
        if (j == mine)
            continue;
        Strip other = all[j];
        V delta = sub(p, other.a);
        double along0 = dot(delta, other.u);
        if (fabs(dot(delta, other.n)) > .05 || along0 < -.05 || along0 > other.length + .05)
            continue;
        if (fabs(dot(own.u, other.u)) > .998) {
            V dir = along0 < other.length / 2 ? other.u : mul(other.u, -1);
            if (dot(own.u, dir) * sign < -.998)
                continuation = true;
            continue;
        }
        stem = fmax(stem, other.size->depth * .5);
        /* Two opposing ends form the through wall of a T even when it
           was stored in pieces. The stem must stop at its near face. */
        V outward = along0 < other.length * .5 ? other.u : mul(other.u, -1);
        for (int k = 0; k < count_arms && through; k++)
            if (dot(outward, arms[k]) < -.998)
                through = false;
        if (count_arms < COUNT(arms))
            arms[count_arms++] = outward;
        double dx = fabs(other.u.x) - fabs(own.u.x);
        if ((along0 > .05 && along0 < other.length - .05) || dx > 1e-6 ||
            (fabs(dx) < 1e-6 && strcmp(id(own.w), id(other.w)) > 0))
            through = false;
        double den = dot(other.n, own.u);
        if (fabs(den) < 1e-8)
            continue;
        double center = dot(sub(strip_at(other, 0, 0), strip_at(own, 0, 0)), other.n) / den;
        double reach = other.size->depth * .5 / fabs(den);
        double a = center - sign * reach, b = center + sign * reach;
        if (sign * (x - a) > 0 && fabs(x - a) < (own.size->depth + other.size->depth) * 4)
            longest = sign == 1 ? fmin(a, longest) : fmax(a, longest);
        if (sign * (b - x) > 0 && fabs(x - b) < (own.size->depth + other.size->depth) * 4)
            nearest = sign == 1 ? fmax(b, nearest) : fmin(b, nearest);
    }
    if (continuation)
        return (Joint){x, stem, stem > 0 ? TEE_END : INLINE_END};
    if (through && stem > 0)
        return (Joint){longest, stem, LONG_END};
    return (Joint){nearest, stem, BUTT_END};
}
typedef struct {
    Json *o;
    double a, b, lo, hi, sill, head;
    int kings, jacks;
    bool door;
} Rough;
static int rough_order(const void *a, const void *b) {
    return compare_frame_d(&((const Rough *)a)->a, &((const Rough *)b)->a);
}
static Rough rough_frame(Json *o, double base) {
    bool door = is(o, "kind", "door") || (is(o, "kind", "opening") && num(o, "sill") < 1);
    double side = clamp(number(o, "roSide", door ? 1 : .5), 0, 12), width = num(o, "width");
    int jacks = (int)clamp(round(number(o, "trimmers", width > 72 ? 2 : 1)), 0, 4);
    double a = num(o, "offset") - width * .5 - side, b = num(o, "offset") + width * .5 + side;
    return (Rough){o,
                   a,
                   b,
                   a - 1.5 * jacks,
                   b + 1.5 * jacks,
                   base + num(o, "sill") - (door ? 0 : clamp(number(o, "roBottom", .5), 0, 12)),
                   base + num(o, "sill") + num(o, "height") + clamp(number(o, "roTop", side), 0, 12),
                   (int)clamp(round(number(o, "kings", 1)), 0, 4),
                   jacks,
                   door};
}
typedef struct {
    HouseFrame *f;
    Strip strip;
    double start, end, bottom, top_depth;
    double *taken;
    int count, cap;
    Rough *rough;
    int openings;
} PanelFrame;
static double strip_top(Strip st, double x) {
    double q = clamp(x, 0, st.length);
    return st.base + top_at(st.w, st.top, q, q);
}
static double plate_low(PanelFrame *pf, double x) {
    Strip st = pf->strip;
    double slope = strip_top(st, x + .5) - strip_top(st, x - .5);
    return strip_top(st, x) - pf->top_depth * hypot(1, slope);
}
static double stud_top(PanelFrame *pf, double x) {
    return fmin(plate_low(pf, x - .75), plate_low(pf, x + .75));
}
static void vertical_stud(PanelFrame *pf, const char *role, double x, double z0, double z1, bool occupy) {
    Strip st = pf->strip;
    if (z1 - z0 < 1 || x < pf->start + .74 || x > pf->end - .74)
        return;
    if (occupy) {
        for (int j = 0; j < pf->count; j++)
            if (fabs(pf->taken[j] - x) < 1.49)
                return;
        if (pf->count >= pf->cap) {
            pf->f->limited = true;
            return;
        }
        pf->taken[pf->count++] = x;
    }
    V pos = strip_at(st, x, 0);
    Timber m = board(st.level, st.w, FRAME_WALL, role, st.size, pos, pos, z0, z1);
    m.axis = here3(st.n, 0);
    m.width = 1.5;
    m.plumb = false;
    m.precut = num(st.w, "height");
    frame_add(pf->f, m);
}
static void horizontal_plate(PanelFrame *pf, const char *role, double a, double b, double top, double depth) {
    if (b - a < .5 || depth < .25)
        return;
    Strip st = pf->strip;
    V x = strip_at(st, a, 0), y = strip_at(st, b, 0);
    Timber m = board(st.level, st.w, FRAME_WALL, role, st.size, x, y, top - depth * .5, top - depth * .5);
    m.width = st.size->depth;
    m.depth = depth;
    frame_add(pf->f, m);
}
static bool opening_covers(PanelFrame *pf, double x, double padding) {
    for (int j = 0; j < pf->openings; j++)
        if (x > pf->rough[j].lo - padding && x < pf->rough[j].hi + padding)
            return true;
    return false;
}
static void end_pack(PanelFrame *pf, Joint joint, int sign, Json *s) {
    if (joint.type == INLINE_END)
        return;
    int n = 1;
    double start = .75;
    if (joint.type == LONG_END && !is(s, "wallCorners", "reduced"))
        n = 2;
    if (joint.type == TEE_END) {
        if (is(s, "wallIntersections", "reduced"))
            return;
        start += joint.stem;
    }
    for (int i = 0; i < n; i++) {
        double x = joint.x + sign * (start + i * 1.5);
        vertical_stud(pf, joint.type == BUTT_END ? "end-stud" : "corner-stud", x, pf->bottom, stud_top(pf, x),
                      true);
    }
}
static void opening_frame(PanelFrame *pf, Rough r, Json *p) {
    Strip st = pf->strip;
    double limit = fmin(stud_top(pf, r.lo), stud_top(pf, r.hi)), head = fmin(limit, r.head);
    const Lumber *stock =
        *text(r.o, "headerSize") ? lumber(text(r.o, "headerSize")) : header_stock(p, num(r.o, "width"));
    double room = limit - head, depth = room <= stock->depth + 1.5 ? room : stock->depth;
    int plies = (int)clamp(round(number(settings(p), "headerPlies", 2)), 1,
                           fmin(4, floor(st.size->depth / 1.5 + .00001)));
    if (depth >= .5)
        for (int j = 0; j < plies; j++) {
            double off = plies == 1 ? 0 : (st.size->depth - 1.5) * (j / (plies - 1.) - .5);
            Timber m = board(st.level, st.w, FRAME_WALL, "header", stock, strip_at(st, r.lo, off),
                             strip_at(st, r.hi, off), head + depth * .5, head + depth * .5);
            m.width = 1.5;
            m.depth = depth;
            m.plies = plies;
            if (!j)
                snprintf(m.label, sizeof m.label, "%d-%s HDR", plies, stock->size);
            frame_add(pf->f, m);
        }
    bool sill = !r.door && r.sill - pf->bottom > 1.5;
    if (sill)
        horizontal_plate(pf, "rough-sill", r.a, r.b, r.sill, 1.5);
    double x0 = pf->start + fmax(1, ceil((r.lo - pf->start + .74) / st.spacing)) * st.spacing;
    for (double x = x0; x <= r.hi - .74 && x < pf->end - .75 && !pf->f->limited; x += st.spacing) {
        if (x + st.spacing <= x) {
            pf->f->limited = true;
            break;
        }
        double top = stud_top(pf, x);
        if (top - head - depth >= 1.5)
            vertical_stud(pf, "cripple", x, head + depth, top, false);
        if (sill && x > r.a + 2.24 && x < r.b - 2.24 && r.sill - pf->bottom >= 3)
            vertical_stud(pf, "cripple", x, pf->bottom, r.sill - 1.5, false);
    }
    if (sill && r.sill - pf->bottom >= 3) {
        vertical_stud(pf, "cripple", r.a + .75, pf->bottom, r.sill - 1.5, false);
        if (r.b - r.a >= 3)
            vertical_stud(pf, "cripple", r.b - .75, pf->bottom, r.sill - 1.5, false);
    }
}
static void top_plates(PanelFrame *pf, int count0) {
    Strip st = pf->strip;
    int cap = 4 + st.top.n * 2;
    double *breaks = resize(NULL, (size_t)cap * sizeof(double));
    int n = 0;
    breaks[n++] = pf->start;
    breaks[n++] = pf->end;
    if (pf->start < -.5 && pf->end > .5)
        breaks[n++] = 0;
    if (pf->start < st.length - .5 && pf->end > st.length + .5)
        breaks[n++] = st.length;
    for (int j = 0; j < st.top.n; j++) {
        Rise a = st.top.items[j];
        if (a.a > pf->start + .5 && a.a < pf->end - .5)
            breaks[n++] = a.a;
        if (a.b > pf->start + .5 && a.b < pf->end - .5)
            breaks[n++] = a.b;
    }
    n = sort_offsets(breaks, n);
    for (int j = 1; j < n; j++) {
        double x = breaks[j - 1], y = breaks[j],
               za = st.base + top_at(st.w, st.top, clamp(x, 0, st.length), (x + y) * .5),
               zb = st.base + top_at(st.w, st.top, clamp(y, 0, st.length), (x + y) * .5);
        /* Roof and ceiling regions can introduce several boundaries on a
           single straight plate. Keep only actual bends and steps. */
        while (j + 1 < n) {
            double next = breaks[j + 1], mid = (y + next) * .5;
            double join = st.base + top_at(st.w, st.top, clamp(y, 0, st.length), mid);
            double z = st.base + top_at(st.w, st.top, clamp(next, 0, st.length), mid);
            if (fabs(join - zb) > .001 || fabs(za + (z - za) * (y - x) / (next - x) - zb) > .001)
                break;
            y = next;
            zb = z;
            j++;
        }
        double secant = hypot(y - x, zb - za) / fmax(.01, y - x);
        for (int k = 0; k < count0; k++) {
            double delta = (k + .5) * 1.5 * fmin(5, secant);
            Timber m = board(st.level, st.w, FRAME_WALL, "top-plate", st.size, strip_at(st, x, 0),
                             strip_at(st, y, 0), za - delta, zb - delta);
            m.width = st.size->depth;
            m.depth = 1.5;
            frame_add(pf->f, m);
        }
    }
    free(breaks);
}

static void frame_strip(HouseFrame *f, Strip st, Json *p, Joint start, Joint end, Rough *rough, int openings) {
    if (end.x - start.x < 3 || f->limited)
        return;
    Json *s = settings(p);
    int nt = (int)clamp(number(s, "topPlates", 2), 1, 3), nb = (int)clamp(number(s, "bottomPlates", 1), 1, 2);
    int cap = (int)clamp(ceil((end.x - start.x) / st.spacing) + 32 + openings * 16., 32, 16384);
    PanelFrame pf = {.f = f,
                     .strip = st,
                     .start = start.x,
                     .end = end.x,
                     .bottom = st.base + nb * 1.5,
                     .top_depth = nt * 1.5,
                     .taken = resize(NULL, (size_t)cap * sizeof(double)),
                     .cap = cap,
                     .rough = rough,
                     .openings = openings};
    for (int pass = 0; pass < 2; pass++)
        for (int i = 0; i < openings; i++) {
            Rough r = rough[i];
            double head = fmin(r.head, fmin(stud_top(&pf, r.lo), stud_top(&pf, r.hi)));
            for (int j = 0; j < (pass ? r.kings : r.jacks); j++)
                for (int k = 0; k < 2; k++) {
                    double x = (k ? r.b : r.a) + (k ? 1 : -1) * (.75 + 1.5 * (j + (pass ? r.jacks : 0)));
                    vertical_stud(&pf, pass ? "king" : "jack", x, pf.bottom, pass ? stud_top(&pf, x) : head,
                                  true);
                }
        }
    end_pack(&pf, start, 1, s);
    end_pack(&pf, end, -1, s);
    int steps = 0;
    for (double x = start.x + st.spacing; x < end.x - .75 && !f->limited; x += st.spacing) {
        if (++steps > 16384 || x + st.spacing <= x) {
            f->limited = true;
            break;
        }
        if (!opening_covers(&pf, x, 2.25))
            vertical_stud(&pf, "stud", x, pf.bottom, stud_top(&pf, x), true);
    }
    for (int i = 0; i < openings; i++)
        opening_frame(&pf, rough[i], p);
    if (flag(s, st.exterior ? "wallBlockingExt" : "wallBlockingInt")) {
        int n = sort_offsets(pf.taken, pf.count);
        for (int i = 1; i < n; i++) {
            double a = pf.taken[i - 1] + .75, b = pf.taken[i] - .75;
            if (b - a >= 1 && !opening_covers(&pf, (a + b) * .5, 1.5))
                horizontal_plate(
                    &pf, "blocking", a, b,
                    st.base + wall_top(st.w, clamp(start.x, 0, st.length)) * .5 + (i % 2 ? 0 : 1.5), 1.5);
        }
    }
    double cursor = start.x;
    for (int i = 0; i <= openings; i++) {
        if (i < openings && !rough[i].door)
            continue;
        double right = i < openings ? fmin(rough[i].a, end.x) : end.x;
        for (int j = 1; j <= nb; j++)
            horizontal_plate(&pf, "bottom-plate", cursor, right, st.base + 1.5 * j, 1.5);
        if (i < openings)
            cursor = fmax(cursor, rough[i].b);
    }
    top_plates(&pf, nt);
    free(pf.taken);
}
static void frame_walls(HouseFrame *f, Json *p, Json *l, const Faces *faces, int index) {
    Json *walls = get(p, "walls"), *ops = get(p, "openings");
    Strip *all = resize(NULL, sizeof(Strip) * (size_t)count(walls));
    int n = 0;
    Profiles profiles = build_wall_profiles(app.lib, p, index, faces);
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", id(l)) || !framed_wall(p, w))
            continue;
        bool outer = *text(w, "extSide") != 0;
        for (int j = 0; j < faces->edges && !outer; j++) {
            Stretch e = faces->edge[j];
            if (e.wall == w)
                outer = (e.left < 0) != (e.right < 0);
        }
        Strip st = wall_strip(p, l, w, outer);
        st.top = wall_profile(profiles, w);
        all[n++] = st;
    }
    double *breaks = resize(NULL, (2 * (size_t)count(walls) + 2) * sizeof(double));
    Rough *rough = resize(NULL, (size_t)(count(ops) + 1) * sizeof(Rough));
    for (int i = 0; i < n && !f->limited; i++) {
        Strip st = all[i];
        int m = 0;
        breaks[m++] = 0;
        breaks[m++] = st.length;
        EACH (walls, j) {
            Json *branch = at(walls, j);
            if (branch == st.w || !is(branch, "levelId", id(l)) || fabs(dot(unit(vec(branch)), st.u)) >= .998)
                continue;
            for (int k = 0; k < 2; k++) {
                V delta = sub(pt(branch, k ? "b" : "a"), st.a);
                double x = dot(delta, st.u);
                if (x > .01 && x < st.length - .01 && fabs(dot(delta, st.n)) < .05)
                    breaks[m++] = x;
            }
        }
        m = sort_offsets(breaks, m);
        for (int j = 1; j < m; j++) {
            Joint start = joint_at(all, n, i, breaks[j - 1], 1), end = joint_at(all, n, i, breaks[j], -1);
            int openings = 0;
            EACH (ops, k) {
                Json *o = at(ops, k);
                if (is(o, "wallId", id(st.w)) && num(o, "offset") >= breaks[j - 1] &&
                    num(o, "offset") < breaks[j])
                    rough[openings++] = rough_frame(o, st.base);
            }
            qsort(rough, (size_t)openings, sizeof(Rough), rough_order);
            Strip segment = st;
            V pos = add(st.a, mul(st.u, .5 * (breaks[j - 1] + breaks[j])));
            for (int k = 0; k < faces->edges; k++) {
                Stretch e = faces->edge[k];
                if (e.wall != st.w || dist(pos, closest(pos, e.a, e.b)) > .01)
                    continue;
                bool exterior = (e.left < 0) != (e.right < 0);
                if (exterior != st.exterior && (e.left >= 0 || e.right >= 0)) {
                    segment = wall_strip(p, l, st.w, exterior);
                    segment.top = st.top;
                }
                break;
            }
            frame_strip(f, segment, p, start, end, rough, openings);
        }
    }
    free(breaks);
    free(rough);
    free(profiles.items);
    free(all);
}

typedef struct {
    V a, b;
    double width;
} Support;
typedef struct {
    Json *p, *level, *owner, *holes;
    HouseFrame *f;
    Support *supports;
    int supports_n;
    const Lumber *stock;
    double z, spacing, lap;
    int group;
    bool rims, blocks, ref;
    V reference;
} Platform;
static Range1 span_of(Json *ring, V u) {
    Range1 span = {INFINITY, -INFINITY};
    EACH (ring, j) {
        double x = dot(xy(at(ring, j)), u);
        span.lo = fmin(x, span.lo);
        span.hi = fmax(x, span.hi);
    }
    return span;
}
static V midpoint(V a, V b) {
    return mul(add(a, b), .5);
}
static int layout_positions(Range1 r, double spacing, double width, double ref, double *positions, int cap) {
    if (r.hi - r.lo < .5 || cap < 1)
        return 0;
    if (r.hi - r.lo < width) {
        positions[0] = (r.lo + r.hi) * .5;
        return 1;
    }
    double first = r.lo + width * .5, last = r.hi - width * .5;
    int n = 0;
    positions[n++] = first;
    double x = ref + ceil((first + width * .99 - ref) / spacing - 1e-9) * spacing;
    if (ref == r.lo)
        x = fmax(x, r.lo + spacing);
    while (x < last - width * .99 && n < cap - 1) {
        if (x - positions[n - 1] >= width * .99)
            positions[n++] = x;
        if (x + spacing <= x)
            break;
        x += spacing;
    }
    if (n < cap && last - positions[n - 1] >= width * .99)
        positions[n++] = last;
    return n;
}
static bool floor_enabled(Json *p, Json *l, int index) {
    Json *s = settings(p);
    if (index > 0)
        return true;
    if (!is(l, "kind", "floor") || is(s, "frameFirstFloor", "no"))
        return false;
    if (is(s, "frameFirstFloor", "yes"))
        return true;
    return number(s, "grade", 0) < num(l, "elevation") - num(l, "floorThickness") + .5;
}
static V lines_meet(V a, V u, V b, V n) {
    double den = cross(u, n);
    if (fabs(den) < 1e-7)
        return b;
    V x = add(a, mul(u, cross(sub(b, a), n) / den));
    return dist(x, b) > fmax(48, dist(a, b) * 6) ? b : x;
}
static Json *platform_ring(Json *p, Json *l, const Faces *faces, Room r) {
    if (r.n < 3 || !r.edges)
        return NULL;
    V *a = resize(NULL, (size_t)r.n * 2 * sizeof(V)), *u = a + r.n;
    for (int i = 0; i < r.n; i++) {
        int k = r.edges[i];
        Stretch e = faces->edge[k / 2];
        Json *w = e.wall;
        a[i] = k & 1 ? e.b : e.a;
        u[i] = unit(sub(k & 1 ? e.a : e.b, a[i]));
        bool outer = (e.left < 0) != (e.right < 0);
        if (!outer)
            continue;
        V out = mul(perp(u[i]), -1);
        double offset = num(w, "thickness") * .5;
        if (framed_wall(p, w)) {
            Strip st = wall_strip(p, l, w, true);
            offset = st.size->depth * .5 + dot(st.n, out) * st.offset;
        }
        a[i] = add(a[i], mul(out, offset));
    }
    Json *ring = node(ARRAY);
    for (int i = 0; i < r.n; i++) {
        int j = (i + r.n - 1) % r.n;
        V prev = add(a[j], mul(u[j], dot(sub(a[i], a[j]), u[j])));
        /* A change from an outside to an inside stretch needs a step.
           Joining the two offsets with a diagonal crosses the slab. */
        if (dot(u[j], u[i]) > .999999 && dist(prev, a[i]) > .001)
            push(ring, point(prev));
        Json *corner = push(ring, point(lines_meet(prev, u[j], a[i], u[i])));
        Stretch e = faces->edge[r.edges[i] / 2];
        if ((e.left < 0) != (e.right < 0))
            setbool(corner, "outer", true);
    }
    free(a);
    if (polygon_signed_area(ring) < 1) {
        drop(ring);
        return NULL;
    }
    return ring;
}
static bool floored_room(Json *p, Room r, int level) {
    const char *kind = room_kind(app.lib, p, r.tag);
    /* The garage floor is poured on the foundation, even when the
       adjacent house floor spans a basement or crawlspace. */
    if (SAME(kind, "garage") && flag(get(p, "foundation"), "built") &&
        at(get(p, "levels"), level) == site_floor(p))
        return false;
    return !SAME(kind, "exterior") && !SAME(kind, "open-below") && !is(r.tag, "type", "deck") &&
           (level > 0 || (!SAME(kind, "garage") && !is_platform(p, r.tag)));
}
double room_subfloor_area(Json *p, int level, const Faces *faces, int index) {
    Json *l = at(get(p, "levels"), level);
    if (!l || !faces || index < 0 || index >= faces->n || !floor_enabled(p, l, level) ||
        !floored_room(p, faces->room[index], level))
        return 0;
    Json *ring = platform_ring(p, l, faces, faces->room[index]);
    double area = fabs(polygon_signed_area(ring));
    drop(ring);
    return area;
}
static void support_add(Platform *g, V a, V b, double width) {
    if (dist(a, b) < 1)
        return;
    if (g->supports_n >= 2048) {
        g->f->limited = true;
        return;
    }
    V u = unit(sub(b, a));
    for (int i = 0; i < g->supports_n; i++) {
        Support s = g->supports[i];
        if (fabs(cross(sub(s.b, a), u)) > .5 || fabs(cross(sub(s.a, a), u)) > .5)
            continue;
        double x = dot(sub(s.a, a), u), y = dot(sub(s.b, a), u);
        double lo = fmin(x, y), hi = fmax(x, y);
        if (lo > dist(a, b) + .5 || hi < -.5)
            continue;
        b = add(a, mul(u, fmax(hi, dist(a, b))));
        a = add(a, mul(u, fmin(lo, 0)));
        width = fmax(width, s.width);
        g->supports[i] = g->supports[--g->supports_n];
        i = -1;
    }
    g->supports[g->supports_n++] = (Support){a, b, width};
}
static void find_supports(Platform *g, bool first_floor) {
    Json *p = g->p, *walls = get(p, "walls"), *lines = get(p, "framingLines"), *beams = get(p, "beams");
    g->supports = resize(NULL, 2048 * sizeof(Support));
    if (!first_floor) {
        Faces faces = detect(p, id(g->level));
        if (faces.limited)
            g->f->limited = true;
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (!is(w, "levelId", id(g->level)))
                continue;
            if (flag(w, "bearing") || is(w, "kind", "foundation") || is(w, "typeId", "concrete"))
                support_add(g, pt(w, "a"), pt(w, "b"), num(w, "thickness"));
        }
        for (int i = 0; i < faces.edges; i++) {
            Stretch e = faces.edge[i];
            Json *w = e.wall;
            if ((e.left < 0) != (e.right < 0) && !flag(w, "bearing") && framed_wall(p, w))
                support_add(g, e.a, e.b, num(w, "thickness"));
        }
        free_faces(&faces);
        EACH (beams, i) {
            Json *o = at(beams, i);
            if (is(o, "levelId", id(g->level)))
                support_add(g, pt(o, "a"), pt(o, "b"), num(o, "width"));
        }
    }
    bool marked = false;
    Json *first = site_floor(g->p);
    EACH (lines, j) {
        Json *o = at(lines, j);
        if (!marked && is(o, "kind", "reference-marker") && is(o, "levelId", id(first)))
            g->reference = pt(o, "a");
        if (!is(o, "levelId", id(g->level)))
            continue;
        if (is(o, "kind", "bearing-line"))
            support_add(g, pt(o, "a"), pt(o, "b"), 0);
        if (!marked && is(o, "kind", "reference-marker")) {
            g->reference = pt(o, "a");
            marked = true;
        }
    }
}

/* Keep the wall type on each platform edge. A bearing cut gets lapped
   joists, a perimeter takes a rim, and adjacent interior edges join. */
enum { PANEL_BOUNDARY, PANEL_INSIDE, PANEL_BEARING };
enum { PANEL_LIMIT = 2048, PANEL_VERTICES = 65536 };
typedef struct FloorPanel {
    V *p, *inset;
    int *kind, n, root;
    Bounds box;
    struct FloorPanel *next;
} FloorPanel;
typedef struct {
    FloorPanel *first, *last, *largest;
    V dir;
    Json *marker;
    int key;
    double center, ref;
} JoistBay;
typedef struct {
    double t;
    int edge;
} EdgeHit;
typedef struct {
    double lo, hi;
    int first, last;
} JoistRun;
typedef struct {
    EdgeHit *hits;
    JoistRun *runs;
    double *cuts;
} BayWork;
static int by_hit(const void *a, const void *b) {
    return compare_frame_d(&((const EdgeHit *)a)->t, &((const EdgeHit *)b)->t);
}
static int by_run(const void *a, const void *b) {
    return compare_frame_d(&((const JoistRun *)a)->lo, &((const JoistRun *)b)->lo);
}
static FloorPanel make_panel(int n) {
    FloorPanel out = {.n = n};
    out.p = resize(NULL, (size_t)(n + 2) * sizeof(V));
    out.kind = resize(NULL, (size_t)(n + 2) * sizeof(int));
    return out;
}
static void free_panel(FloorPanel panel) {
    free(panel.p);
    free(panel.inset);
    free(panel.kind);
}
static double shared_edge(V a, V b, V c, V d) {
    V u = unit(sub(b, a));
    if (fabs(cross(u, sub(c, a))) > 1 || fabs(cross(u, sub(d, a))) > 1)
        return 0;
    double x = dot(u, sub(c, a)), y = dot(u, sub(d, a));
    return fmin(dist(a, b), fmax(x, y)) - fmax(0, fmin(x, y));
}
static bool matching_edges(const FloorPanel *a, const FloorPanel *b) {
    if (a->box.hi.x < b->box.lo.x - 1 || a->box.hi.y < b->box.lo.y - 1 || b->box.hi.x < a->box.lo.x - 1 ||
        b->box.hi.y < a->box.lo.y - 1)
        return false;
    for (int i = 0; i < a->n; i++) {
        if (a->kind[i] != PANEL_INSIDE)
            continue;
        for (int j = 0; j < b->n; j++)
            if (b->kind[j] == PANEL_INSIDE &&
                shared_edge(a->p[i], a->p[(i + 1) % a->n], b->p[j], b->p[(j + 1) % b->n]) > 1)
                return true;
    }
    return false;
}
static int panel_root(FloorPanel *panels, int i) {
    while (i != panels[i].root) {
        panels[i].root = panels[panels[i].root].root;
        i = panels[i].root;
    }
    return i;
}
static int panel_vertex(FloorPanel *a, V point0) {
    for (int i = 0; i < a->n; i++)
        if (dist(a->p[i], point0) < 1e-4)
            return i;
    for (int i = 0; i < a->n; i++) {
        if (dist(point0, closest(point0, a->p[i], a->p[(i + 1) % a->n])) > .0001)
            continue;
        int j = i + 1;
        memmove(a->p + j + 1, a->p + j, (size_t)(a->n - j) * sizeof(V));
        memmove(a->kind + j + 1, a->kind + j, (size_t)(a->n - j) * sizeof(int));
        a->p[j] = point0;
        a->kind[j] = a->kind[i];
        a->n++;
        return j;
    }
    return -1;
}
static FloorPanel panel_side(FloorPanel a, int start, int end) {
    int n = 1 + (end - start + a.n) % a.n;
    FloorPanel side = make_panel(n);
    for (int i = 0; i < n; i++) {
        int j = (start + i) % a.n;
        side.p[i] = a.p[j];
        side.kind[i] = i + 1 == n ? PANEL_BEARING : a.kind[j];
    }
    return side;
}
/* Cut one interior chord at a time. A partial beam must not slice
   through another leg of a concave room beyond the beam's endpoints. */
static bool divide_panel(FloorPanel *panel, Support s, FloorPanel *other, double *t) {
    int hits = 0, n = panel->n;
    V u = unit(sub(s.b, s.a));
    double len = dist(s.a, s.b);
    for (int i = 0; i < n; i++) {
        V a = sub(panel->p[i], s.a), b = sub(panel->p[(i + 1) % n], s.a);
        double x = cross(u, a), y = cross(u, b);
        if (fabs(x) < 1e-7)
            t[hits++] = dot(a, u);
        else if (fabs(y) >= 1e-7 && (x < 0) != (y < 0))
            t[hits++] = dot(interpolate(a, b, x / (x - y)), u);
    }
    if (hits < 2)
        return false;
    qsort(t, (size_t)hits, sizeof(double), compare_frame_d);
    for (int i = 1; i < hits; i++) {
        if (t[i] - t[i - 1] < .5 || t[i - 1] < -12 || t[i] > len + 12)
            continue;
        V a = add(s.a, mul(u, t[i - 1])), b = add(s.a, mul(u, t[i])), mid = midpoint(a, b);
        if (!inside(mid, panel->p, n))
            continue;
        bool clear = true;
        for (int j = 0; j < n && clear; j++)
            if (dist(mid, closest(mid, panel->p[j], panel->p[(j + 1) % n])) < s.width * .5 + 3)
                clear = false;
        if (!clear)
            continue;
        FloorPanel work = make_panel(n);
        memcpy(work.p, panel->p, (size_t)n * sizeof(V));
        memcpy(work.kind, panel->kind, (size_t)n * sizeof(int));
        int x = panel_vertex(&work, a), y = panel_vertex(&work, b);
        if (x >= 0 && y >= 0) {
            if (dist(work.p[x], a) > .0001)
                x++;
            FloorPanel left = panel_side(work, x, y), right = panel_side(work, y, x);
            if (left.n >= 3 && right.n >= 3 && ring_area(left.p, left.n) > 1 &&
                ring_area(right.p, right.n) > 1) {
                free_panel(*panel);
                *panel = left;
                *other = right;
                free_panel(work);
                return true;
            }
            free_panel(left);
            free_panel(right);
        }
        free_panel(work);
    }
    return false;
}
static int panel_groups(Platform *g, Json *rings, FloorPanel *panels, JoistBay *bays, BayWork *work,
                        int *num_panels) {
    int n = 0, points = 0;
    EACH (rings, i) {
        Json *ring = at(rings, i);
        if (count(ring) < 3)
            continue;
        if (n >= PANEL_LIMIT || count(ring) > PANEL_VERTICES - points) {
            g->f->limited = true;
            break;
        }
        FloorPanel *pc = panels + n++;
        *pc = make_panel(count(ring));
        points += pc->n;
        EACH (ring, k) {
            pc->p[k] = xy(at(ring, k));
            pc->kind[k] = flag(at(ring, k), "outer") ? PANEL_BOUNDARY : PANEL_INSIDE;
        }
        for (int k = 0; k < pc->n; k++) {
            if (pc->kind[k] != PANEL_INSIDE)
                continue;
            V a = pc->p[k], b = pc->p[(k + 1) % pc->n];
            for (int j = 0; j < g->supports_n; j++) {
                Support s = g->supports[j];
                if (shared_edge(a, b, s.a, s.b) > .5 * dist(a, b)) {
                    pc->kind[k] = PANEL_BEARING;
                    break;
                }
            }
        }
    }
    double *tmp = resize(NULL, (size_t)(points + 4 * PANEL_LIMIT + 1) * sizeof(double));
    for (int i = 0; i < g->supports_n && !g->f->limited; i++) {
        for (int j = 0; j < n; j++) {
            FloorPanel extra;
            if (!divide_panel(panels + j, g->supports[i], &extra, tmp))
                continue;
            if (n >= PANEL_LIMIT || points > PANEL_VERTICES - 4) {
                free_panel(extra);
                g->f->limited = true;
                break;
            }
            panels[n++] = extra;
            points += 4;
            j--;
        }
    }
    free(tmp);
    *num_panels = n;
    if (g->f->limited || !n)
        return 0;
    work->hits = resize(NULL, (size_t)points * sizeof(EdgeHit));
    work->runs = resize(NULL, (size_t)points * sizeof(JoistRun));
    work->cuts = resize(NULL, (size_t)(g->supports_n + 2) * sizeof(double));
    for (int i = 0; i < n; i++) {
        FloorPanel *pc = panels + i;
        pc->root = i;
        for (int j = 0; j < pc->n; j++)
            include(&pc->box, pc->p[j]);
        for (int j = 0; j < i; j++) {
            int x = panel_root(panels, i), y = panel_root(panels, j);
            if (x != y && matching_edges(pc, panels + j))
                panels[x].root = y;
        }
    }
    int *indices = resize(NULL, (size_t)n * sizeof(int)), used = 0;
    for (int i = 0; i < n; i++)
        indices[i] = -1;
    for (int i = 0; i < n; i++) {
        int root = panel_root(panels, i);
        if (indices[root] < 0) {
            indices[root] = used;
            bays[used++] = (JoistBay){0};
        }
        JoistBay *bay = bays + indices[root];
        FloorPanel *pc = panels + i;
        if (bay->last)
            bay->last->next = pc;
        else
            bay->first = pc;
        bay->last = pc;
        if (!bay->largest || ring_area(pc->p, pc->n) > ring_area(bay->largest->p, bay->largest->n))
            bay->largest = pc;
    }
    free(indices);
    return used;
}
static int bay_runs(const JoistBay *bay, BayWork *work, V origin, V u) {
    JoistRun *runs = work->runs;
    EdgeHit *hits = work->hits;
    int n = 0;
    for (FloorPanel *pc = bay->first; pc; pc = pc->next) {
        V *pts = pc->inset ? pc->inset : pc->p;
        int k = 0;
        for (int j = 0; j < pc->n; j++) {
            V a = sub(pts[j], origin), b = sub(pts[(j + 1) % pc->n], origin);
            double x = cross(u, a), y = cross(u, b);
            if ((x > 0) != (y > 0))
                hits[k++] = (EdgeHit){dot(interpolate(a, b, x / (x - y)), u), pc->kind[j]};
        }
        if (k > 1)
            qsort(hits, (size_t)k, sizeof(EdgeHit), by_hit);
        for (int j = 1; j < k; j += 2)
            if (hits[j].t - hits[j - 1].t > 1e-6)
                runs[n++] = (JoistRun){hits[j - 1].t, hits[j].t, hits[j - 1].edge, hits[j].edge};
    }
    if (n > 1)
        qsort(runs, (size_t)n, sizeof(JoistRun), by_run);
    int m = 0;
    for (int j = 0; j < n; j++) {
        if (m && runs[j].lo <= runs[m - 1].hi + .6) {
            if (runs[j].hi > runs[m - 1].hi) {
                runs[m - 1].hi = runs[j].hi;
                runs[m - 1].last = runs[j].last;
            }
        } else
            runs[m++] = runs[j];
    }
    return m;
}
static Range1 bay_span(const JoistBay *bay, V dir) {
    Range1 r = {INFINITY, -INFINITY};
    for (FloorPanel *pc = bay->first; pc; pc = pc->next) {
        V *pts = pc->inset ? pc->inset : pc->p;
        for (int j = 0; j < pc->n; j++) {
            double t = dot(pts[j], dir);
            r.lo = fmin(r.lo, t);
            r.hi = fmax(r.hi, t);
        }
    }
    return r;
}
static Json *direction_line(Platform *g, const JoistBay *bay) {
    Json *lines = get(g->p, "framingLines");
    EACH (lines, i) {
        Json *o = at(lines, i);
        if (!is(o, "kind", "joist-direction") || !is(o, "levelId", id(g->level)) || length(vec(o)) <= 1)
            continue;
        V mid = midpoint(pt(o, "a"), pt(o, "b"));
        for (FloorPanel *pc = bay->first; pc; pc = pc->next)
            if (inside(mid, pc->p, pc->n))
                return o;
    }
    return NULL;
}
static void add_joist(const Platform *g, V a, V b, const char *role, double width) {
    if (dist(a, b) < .75)
        return;
    Timber m = board(g->level, g->owner, g->group, role, g->stock, a, b, g->z, g->z);
    if (width > 0)
        m.width = width;
    frame_add(g->f, m);
}
static int hole_gaps(Json *holes, V origin, V dir, double lo, double hi, double offset, Range1 *out, int cap) {
    int n = 0;
    EACH (holes, i) {
        Json *q = at(holes, i);
        if (n >= cap)
            break;
        int k = ring_spans(q, origin, dir, lo, hi, out + n, cap - n);
        for (int j = 0; j < k; j++) {
            out[n].lo -= offset;
            out[n].hi += offset;
            n++;
        }
    }
    for (int i = 1; i < n; i++) {
        Range1 x = out[i];
        int j = i;
        while (j && x.lo < out[j - 1].lo) {
            out[j] = out[j - 1];
            j--;
        }
        out[j] = x;
    }
    return n;
}
static int cut_supports(Platform *g, V a, V u, double lo, double hi, double *cuts, int cap) {
    int n = 0;
    cuts[n++] = lo;
    cuts[n++] = hi;
    for (int i = 0; i < g->supports_n && n < cap; i++) {
        Support s = g->supports[i];
        V d = unit(sub(s.b, s.a));
        double den = cross(u, d), clear = s.width * .5 + 3;
        if (fabs(den) < .42)
            continue;
        double t = cross(sub(s.a, a), d) / den, r = cross(sub(s.a, a), u) / den;
        if (t > lo + clear && t < hi - clear && r > -2 && r < dist(s.a, s.b) + 2)
            cuts[n++] = t;
    }
    n = sort_offsets(cuts, n);
    int m = 1;
    for (int i = 1; i + 1 < n; i++)
        if (cuts[i] - cuts[m - 1] > 1)
            cuts[m++] = cuts[i];
    if (n > 1)
        cuts[m++] = cuts[n - 1];
    return m;
}

static V forward_span(V u) {
    if (u.x < -1e-9 || (fabs(u.x) <= 1e-9 && u.y < 0))
        u = mul(u, -1);
    return u;
}
static V choose_span(Platform *g, JoistBay *bay, BayWork *work) {
    if (bay->marker)
        return forward_span(unit(vec(bay->marker)));
    /* Sample the principal room axes, including any intermediate
       bearings. Compare the longest clear runs first and the mean
       run for directions whose maxima round to the same 3 inches. */
    V dirs[72];
    double weight[72] = {0};
    int count0 = 0;
    for (FloorPanel *pc = bay->first; pc; pc = pc->next)
        for (int i = 0; i < pc->n; i++) {
            V delta = sub(pc->p[(i + 1) % pc->n], pc->p[i]);
            double len = length(delta);
            if (len < 6)
                continue;
            V dir = forward_span(unit(delta));
            int j = 0;
            while (j < count0 && fabs(cross(dirs[j], dir)) >= .04998)
                j++;
            if (j == count0) {
                if (count0 >= COUNT(dirs))
                    continue;
                dirs[count0++] = dir;
            }
            weight[j] += len;
        }
    if (!count0)
        dirs[count0++] = v(1, 0);
    V choices[4];
    int nc = 0;
    for (int i = 0; i < 2 && i < count0; i++) {
        int best = 0;
        for (int j = 1; j < count0; j++)
            if (weight[j] > weight[best] + 1e-7)
                best = j;
        weight[best] = -1;
        for (int k = 0; k < 2; k++) {
            V u = k ? forward_span(perp(dirs[best])) : dirs[best];
            int j = 0;
            while (j < nc && fabs(cross(choices[j], u)) >= .04998)
                j++;
            if (j == nc)
                choices[nc++] = u;
        }
    }
    double best_max = INFINITY, best_mean = INFINITY;
    V chosen = v(1, 0);
    for (int k = 0; k < nc; k++) {
        V u = choices[k], axis = perp(u);
        Range1 r = bay_span(bay, axis);
        double step = fmax(6, (r.hi - r.lo) / 48), longest = 0, total = 0;
        int n = 0;
        for (int sample = 0; sample < 48; sample++) {
            double t = r.lo + (sample + .5) * step;
            if (t >= r.hi)
                break;
            V origin = mul(axis, t);
            int m = bay_runs(bay, work, origin, u);
            for (int j = 0; j < m; j++) {
                JoistRun run = work->runs[j];
                int c = cut_supports(g, origin, u, run.lo, run.hi, work->cuts, g->supports_n + 2);
                for (int i = 1; i < c; i++) {
                    double len = work->cuts[i] - work->cuts[i - 1];
                    longest = fmax(longest, len);
                    total += len;
                    n++;
                }
            }
        }
        double mean = n ? total / n : 0, key = round(longest / 3);
        if (key < best_max || (key == best_max && mean < best_mean - .5)) {
            chosen = u;
            best_max = key;
            best_mean = mean;
        }
    }
    return chosen;
}
static void prepare_bay(Platform *g, JoistBay *bay, BayWork *work) {
    bay->marker = direction_line(g, bay);
    V dir = bay->dir = choose_span(g, bay, work);
    double angle = atan2(dir.y, dir.x) * 180 / PI;
    bay->key = (int)round(fmod(angle + 360, 180)) % 180;
    bay->ref = bay_span(bay, perp(dir)).lo;
    int vertices = 0;
    for (FloorPanel *pc = bay->first; pc; pc = pc->next) {
        vertices += pc->n;
        for (int j = 0; j < pc->n; j++)
            bay->center += dot(pc->p[j], dir);
    }
    bay->center /= vertices;
}
static void frame_joist_line(Platform *g, const JoistBay *bay, BayWork *work, Json *padded, double pos,
                             bool interior, bool shifted) {
    V u = bay->dir, axis = perp(u);
    Range1 holes[256];
    V origin = mul(axis, pos);
    int n = bay_runs(bay, work, origin, u);
    for (int i = 0; i < n && !g->f->limited; i++) {
        JoistRun r = work->runs[i];
        double *cuts = work->cuts;
        int m = cut_supports(g, origin, u, r.lo, r.hi, cuts, g->supports_n + 2);
        for (int j = 1; j < m; j++) {
            double a = cuts[j - 1], b = cuts[j];
            double side = interior && g->lap && !(j & 1) ? (shifted ? -1 : 1) * g->stock->width : 0;
            V line = add(origin, mul(axis, side));
            if (j > 1 || r.first == PANEL_BEARING)
                a -= g->lap;
            if (j + 1 < m || r.last == PANEL_BEARING)
                b += g->lap;
            int h = hole_gaps(padded, line, u, a, b, .01, holes, COUNT(holes));
            if (h >= COUNT(holes)) {
                g->f->limited = true;
                return;
            }
            double x = a;
            for (int k = 0; k <= h; k++) {
                double y = k < h ? fmin(b, holes[k].lo) : b;
                if (y - x >= 6)
                    add_joist(g, add(line, mul(u, x)), add(line, mul(u, y)),
                              g->group == FRAME_FLOOR ? "floor-joist" : "ceiling-joist", 0);
                if (k < h)
                    x = fmax(x, holes[k].hi);
            }
        }
    }
}
static void block_between(Platform *g, V dir, V axis, int start, int prev_end, int mid, int end, int parity,
                          double s0, double s1) {
    HouseFrame *f = g->f;
    for (int i = start; i < prev_end; i++) {
        Timber m = f->items[i];
        V a = flat(m.a), b = flat(m.b);
        if (dist(a, b) <= 96)
            continue;
        V center = midpoint(a, b);
        for (int j = mid; j < end; j++) {
            Timber other = f->items[j];
            double t = dot(center, dir);
            if (s1 - s0 > g->spacing * 1.6 || s1 - s0 < g->stock->width + 2 ||
                t <= dot(flat(other.a), dir) + 1 || t >= dot(flat(other.b), dir) - 1)
                continue;
            t += (parity & 1) ? .75 : -.75;
            V x = position2(dir, axis, t, s0 + g->stock->width * .5),
              y = position2(dir, axis, t, s1 - g->stock->width * .5);
            add_joist(g, x, y, "blocking", 1.5);
            break;
        }
    }
}

/* Set back only the outside edges crossed by the joists. Parallel
   sides and the edge of an adjoining room do not take a rim board. */
static void rim_joists(Platform *g, JoistBay *bay) {
    if (!g->rims)
        return;
    for (FloorPanel *pc = bay->first; pc; pc = pc->next) {
        int n = pc->n;
        pc->inset = resize(NULL, (size_t)n * sizeof(V));
        V *base = resize(NULL, (size_t)n * 2 * sizeof(V)), *dir = base + n;
        for (int i = 0; i < n; i++) {
            V a = pc->p[i], b = pc->p[(i + 1) % n], u = unit(sub(b, a));
            dir[i] = u;
            base[i] = a;
            if (pc->kind[i] != PANEL_BOUNDARY || fabs(cross(bay->dir, u)) < .5)
                continue;
            V off = mul(perp(u), .75);
            base[i] = add(a, mul(off, 2));
            if (dist(a, b) < 2)
                continue;
            V prev = unit(sub(a, pc->p[(i + n - 1) % n])), next = unit(sub(pc->p[(i + 2) % n], b));
            V x = lines_meet(a, prev, add(a, off), u), y = lines_meet(b, next, add(b, off), u);
            if (dot(sub(y, x), u) > 1)
                add_joist(g, x, y, "rim-joist", 1.5);
        }
        for (int i = 0; i < n; i++) {
            int j = (i + n - 1) % n;
            V prev = add(base[j], mul(dir[j], dot(sub(base[i], base[j]), dir[j])));
            pc->inset[i] = lines_meet(prev, dir[j], base[i], dir[i]);
        }
        free(base);
    }
}
static bool opening_in_bay(const JoistBay *bay, Json *hole) {
    for (FloorPanel *pc = bay->first; pc; pc = pc->next) {
        V *p = pc->inset ? pc->inset : pc->p;
        EACH (hole, i) {
            V a = xy(at(hole, i)), b = xy(at(hole, (i + 1) % count(hole)));
            if (inside(a, p, pc->n))
                return true;
            V ab = sub(b, a);
            for (int j = 0; j < pc->n; j++) {
                V x = p[j], y = p[(j + 1) % pc->n], d = sub(y, x);
                if ((cross(ab, sub(x, a)) > 0) != (cross(ab, sub(y, a)) > 0) &&
                    (cross(d, sub(a, x)) > 0) != (cross(d, sub(b, x)) > 0))
                    return true;
            }
        }
        for (int i = 0; i < pc->n; i++)
            if (in_outline(hole, p[i]))
                return true;
    }
    return false;
}
static Json *padded_opening(Json *hole) {
    int n = count(hole);
    V *points = resize(NULL, (size_t)n * 2 * sizeof(V)), *offset = points + n;
    EACH (hole, i)
        points[i] = xy(at(hole, i));
    if (!offset_ring(points, n, -3, offset)) {
        double sign = ring_area(points, n) > 0 ? -3 : 3;
        for (int i = 0; i < n; i++) {
            V a = points[i], u = unit(sub(a, points[(i + n - 1) % n])), d = unit(sub(points[(i + 1) % n], a));
            offset[i] = lines_meet(add(a, mul(perp(u), sign)), u, add(a, mul(perp(d), sign)), d);
        }
    }
    Json *ring = node(ARRAY);
    for (int i = 0; i < n; i++)
        push(ring, point(offset[i]));
    free(points);
    return ring;
}
static int trim_holes(Platform *g, const JoistBay *bay, BayWork *work, Json *padded, double *trimmer, int cap) {
    int n = 0;
    V dir = bay->dir, axis = perp(dir);
    EACH (g->holes, k) {
        Json *hole = at(g->holes, k);
        bool slab = flag(at(hole, 0), "slab");
        if (count(hole) < 3 || !opening_in_bay(bay, hole))
            continue;
        if (count(hole) > 8192) {
            g->f->limited = true;
            break;
        }
        push(padded, padded_opening(hole));
        double sign = polygon_signed_area(hole) > 0 ? -1 : 1;
        EACH (hole, j) {
            V a = xy(at(hole, j)), b = xy(at(hole, (j + 1) % count(hole))), u = unit(sub(b, a));
            if (dist(a, b) < 6)
                continue;
            for (int side = 0; side < 2; side++) {
                V off = mul(perp(u), sign * (.75 + side * 1.5));
                if (fabs(dot(dir, u)) > .7) {
                    if (n < cap)
                        trimmer[n++] = dot(add(a, off), axis);
                    else
                        g->f->limited = true;
                } else {
                    /* A well can cross a bearing. Clip each header to
                       its own bay so the next one cannot duplicate it. */
                    V start = add(a, off);
                    int m = bay_runs(bay, work, start, u);
                    for (int i = 0; i < m; i++) {
                        double lo = fmax(0, work->runs[i].lo), hi = fmin(dist(a, b), work->runs[i].hi);
                        if (hi - lo > (slab ? 6 : .75))
                            add_joist(g, add(start, mul(u, lo - .01)), add(start, mul(u, hi + .01)),
                                      "hole-header", 1.5);
                    }
                }
            }
        }
    }
    n = sort_offsets(trimmer, n);
    for (int i = 0; i < n; i++) {
        V origin = mul(axis, trimmer[i]);
        int m = bay_runs(bay, work, origin, dir);
        for (int j = 0; j < m; j++)
            add_joist(g, add(origin, mul(dir, work->runs[j].lo)), add(origin, mul(dir, work->runs[j].hi)),
                      "trimmer-joist", 1.5);
    }
    return n;
}
static void frame_bay(Platform g, JoistBay *bay, BayWork *work, double ref, int parity) {
    Json *marker = bay->marker;
    if (marker) {
        if (*text(marker, "size") && !is(marker, "size", "auto"))
            g.stock = lumber(text(marker, "size"));
        if (num(marker, "spacing") >= 4)
            g.spacing = clamp(num(marker, "spacing"), 4, 96);
    }
    double base = num(g.owner, "elevation") - num(g.owner, "floorThickness");
    if (g.group == FRAME_FLOOR)
        g.z = fmax(base, num(g.owner, "elevation") - .75 - g.stock->depth) + g.stock->depth * .5;
    else
        g.z += g.stock->depth * .5;
    V dir = bay->dir, axis = perp(dir);
    rim_joists(&g, bay);
    Range1 span = bay_span(bay, axis);
    double *positions = resize(NULL, 8192 * sizeof(double)), trimmer[512];
    int n = layout_positions(span, g.spacing, g.stock->width, ref, positions, 8192);
    if (n >= 8192)
        g.f->limited = true;
    Json *padded = node(ARRAY);
    int trim = trim_holes(&g, bay, work, padded, trimmer, COUNT(trimmer));
    int prev = -1, prev_end = -1, placed = 0;
    double longest = 0, prev_pos = 0;
    for (int i = 0; i < n && !g.f->limited; i++) {
        double t = positions[i];
        bool skip = false;
        for (int j = 0; j < trim; j++)
            if (fabs(t - trimmer[j]) < g.stock->width + .25) {
                skip = true;
                break;
            }
        if (skip)
            continue;
        bool interior = fmin(t - span.lo, span.hi - t) > g.stock->width * 1.5;
        bool shifted = interior && g.lap && (parity & 1);
        if (shifted)
            t += g.stock->width;
        int before = g.f->n;
        frame_joist_line(&g, bay, work, padded, t, interior, shifted);
        int end = g.f->n;
        if (end == before)
            continue;
        for (int j = before; j < end; j++)
            longest = fmax(longest, timber_length(&g.f->items[j]));
        if (g.blocks && prev >= 0)
            block_between(&g, dir, axis, prev, prev_end, before, end, placed - 1, prev_pos, t);
        prev = before;
        prev_end = end;
        prev_pos = t;
        placed++;
    }
    drop(padded);
    free(positions);
    if (!marker && prev >= 0) {
        FloorPanel *pc = bay->largest;
        V center = {0};
        Json *region = node(ARRAY);
        for (int j = 0; j < pc->n; j++) {
            center = add(center, mul(pc->p[j], 1. / pc->n));
            push(region, point(pc->p[j]));
        }
        if (!inside(center, pc->p, pc->n))
            center = polygon_label(pc->p, pc->n, ring_area(pc->p, pc->n));
        FrameNote note = {.pos = center,
                          .u = dir,
                          .length = clamp(longest * .6, 24, 120),
                          .level = g.level,
                          .parent = g.owner,
                          .group = g.group};
        snprintf(note.label, sizeof note.label, "%s%s @ %g\" O.C.", g.stock->size,
                 g.group == FRAME_CEILING ? " CJ" : "", g.spacing);
        frame_note(g.f, note, region);
        drop(region);
    }
}
/* A wall can remain a single object at a T. Read the sloped top at each
   piece start, including stems that do not divide the room. */
static double stretch_height(Json *p, Stretch e, bool highest) {
    Json *w = e.wall, *walls = get(p, "walls");
    double first = dist(e.a, pt(w, "a")), last = dist(e.b, pt(w, "a"));
    double h = wall_top(w, first);
    if (!get(w, "heightB"))
        return h;
    V dir = unit(vec(w));
    EACH (walls, k) {
        Json *stem = at(walls, k);
        if (stem == w || !is(stem, "levelId", text(w, "levelId")))
            continue;
        for (int j = 0; j < 2; j++) {
            V delta = sub(pt(stem, j ? "b" : "a"), pt(w, "a"));
            double x = dot(delta, dir);
            if (x > first + .01 && x < last - .01 && fabs(cross(dir, delta)) < .05) {
                double top = wall_top(w, x);
                h = highest ? fmax(h, top) : fmin(h, top);
            }
        }
    }
    return h;
}
static double joist_height(Json *p, Json *l, const Faces *faces, int index) {
    double h = ceiling_base(faces, index, num(l, "height"));
    if (index < 0 || index >= faces->n)
        return h;
    Room r = faces->room[index];
    if (num(get(r.tag, "ceiling"), "height") > 0)
        return h;
    for (int j = 0; j < r.n && r.edges; j++) {
        Stretch e = faces->edge[r.edges[j] / 2];
        if (get(e.wall, "heightB") && framed_wall(p, e.wall))
            h = fmin(h, stretch_height(p, e, false));
    }
    return h;
}
static void platform_group(HouseFrame *f, Json *p, Json *l, Json *lines, Json *holes, Json *below, bool ceiling,
                           double height) {
    Json *s = settings(p), *cfg = get(l, "framing");
    const char *bear = text(cfg, ceiling ? "ceilingBear" : "floorBear");
    if (!*bear)
        bear = text(s, "bearJoists");
    Platform g = {
        .p = p,
        .level = !ceiling && below ? below : l,
        .owner = l,
        .holes = holes,
        .f = f,
        .group = ceiling ? FRAME_CEILING : FRAME_FLOOR,
        .stock = joist_stock(p, l, ceiling),
        .spacing = clamp(
            number(cfg, ceiling ? "ceilingSpacing" : "floorSpacing", number(s, "joistSpacing", 16)), 8, 48),
        .lap = SAME(bear, "butt") ? 0 : 4,
        .rims = !ceiling && option(cfg, "rims", option(s, "rimJoists", true)),
        .blocks = !ceiling && option(cfg, "blocking", option(s, "midspanBlocking", true)),
        .ref = option(cfg, ceiling ? "ceilingRef" : "floorRef", flag(s, "floorFramingRef"))};
    find_supports(&g, !ceiling && !below);
    FloorPanel *panels = resize(NULL, PANEL_LIMIT * sizeof(FloorPanel));
    JoistBay *bays = resize(NULL, PANEL_LIMIT * sizeof(JoistBay));
    BayWork work = {0};
    int pieces = 0;
    int n = panel_groups(&g, lines, panels, bays, &work, &pieces);
    for (int i = 0; i < n; i++)
        prepare_bay(&g, bays + i, &work);
    for (int i = 0; i < n && !f->limited; i++) {
        JoistBay *bay = bays + i;
        double ref = bay->ref;
        int parity = 0;
        for (int j = 0; j < n; j++) {
            if (i == j || bay->key != bays[j].key)
                continue;
            ref = fmin(ref, bays[j].ref);
            if (bays[j].center < bay->center - .01 || (fabs(bays[j].center - bay->center) <= .01 && j < i))
                parity++;
        }
        if (g.ref)
            ref = dot(g.reference, perp(bay->dir));
        if (ceiling)
            g.z = num(l, "elevation") + height;
        frame_bay(g, bay, &work, ref, parity);
    }
    for (int i = 0; i < pieces; i++)
        free_panel(panels[i]);
    free(work.hits);
    free(work.runs);
    free(work.cuts);
    free(panels);
    free(bays);
    free(g.supports);
    drop(lines);
    drop(holes);
}
static void platform_frame(HouseFrame *f, Json *p, Json *l, const Faces *faces, int index, bool ceiling) {
    if (!faces->n || (!ceiling && !floor_enabled(p, l, index)))
        return;
    Json *levels = get(p, "levels"), *above = at(levels, index + 1), *below = at(levels, index - 1);
    Json *groups = node(ARRAY);
    Faces upper = {0};
    if (ceiling && above)
        upper = detect(p, id(above));
    for (int j = 0; j < faces->n; j++) {
        Room r = faces->room[j];
        const char *kind = room_kind(app.lib, p, r.tag);
        if (SAME(kind, "exterior") || SAME(kind, "open-below") || is(r.tag, "type", "deck"))
            continue;
        if (ceiling) {
            if (flag(r.tag, "foundationAuto") && is(r.tag, "name", "Garage Slab"))
                continue;
            if (SAME(kind, "attic") || is(get(r.tag, "ceiling"), "type", "cathedral") ||
                is(get(r.tag, "ceiling"), "type", "vaulted"))
                continue;
            int k = upper.room ? room_at(&upper, r.label) : -1;
            if (k >= 0 && !SAME(room_kind(app.lib, p, upper.room[k].tag), "open-below"))
                continue;
            if (is(roof_at(p, id(l), r.label, NULL), "framing", "trusses"))
                continue;
        } else if (!floored_room(p, r, index))
            continue;
        Json *ring = platform_ring(p, l, faces, r);
        if (!ring)
            continue;
        if (!ceiling)
            f->subfloor += fabs(polygon_signed_area(ring));
        double height = ceiling ? joist_height(p, l, faces, j) : 0;
        Json *group = NULL;
        EACH (groups, k)
            if (fabs(num(at(groups, k), "height") - height) < .01) {
                group = at(groups, k);
                break;
            }
        if (!group) {
            group = push(groups, node(OBJECT));
            setnum(group, "height", height);
        }
        push(ensure(group, "rings", ARRAY), ring);
    }
    free_faces(&upper);
    EACH (groups, i) {
        Json *group = at(groups, i);
        Json *holes = ceiling ? NULL : stair_openings(p, index);
        if (!holes)
            holes = node(ARRAY);
        if (!ceiling && flag(get(p, "foundation"), "built") && site_floor(p) == l) {
            for (int j = 0; j < faces->n; j++) {
                Room r = faces->room[j];
                if (!r.edges || !SAME(room_kind(app.lib, p, r.tag), "garage"))
                    continue;
                Json *slab = push(holes, node(ARRAY));
                for (int k = 0; k < r.n; k++) {
                    int edge = r.edges[k];
                    Stretch e = faces->edge[edge / 2];
                    push(slab, point(edge & 1 ? e.b : e.a));
                }
                setbool(at(slab, 0), "slab", true);
            }
        }
        platform_group(f, p, l, copy(get(group, "rings")), holes, below, ceiling, num(group, "height"));
        if (f->limited)
            break;
    }
    drop(groups);
}

typedef struct {
    Json *o, *ring;
    const Lumber *stock;
    V u, t;
    double slope, secant, drop;
    bool truss;
} PitchFrame;
static PitchFrame pitch_frame(Json *r) {
    V u = unit(pt(r, "up")), t = perp(u);
    if (dot(t, sub(pt(r, "baseB"), pt(r, "baseA"))) < 0)
        t = mul(t, -1);
    double slope = num(r, "pitch") / 12, secant = hypot(1, slope), thickness = num(r, "thickness");
    const Lumber *stock = lumber("2x8");
    if (num(r, "rafterDepth") > 1)
        stock = stock_depth(num(r, "rafterDepth"));
    else if (thickness > 0) {
        stock = lumber("2x12");
        while (stock > lumber("2x6") && stock->depth > thickness / secant - 1)
            stock--;
    }
    return (PitchFrame){r,
                        get(r, "outline"),
                        stock,
                        u,
                        t,
                        slope,
                        secant,
                        fmax(0, thickness - stock->depth * secant),
                        is(r, "framing", "trusses") && slope > .05};
}
static double rafter_top(PitchFrame g, V pos) {
    return roof_z(g.o, pos) - g.drop;
}
static V on_slope(PitchFrame g, double x, double y) {
    return position2(g.t, g.u, x, y);
}
static const Lumber *specified_size(Json *o, const char *key, const char *fallback) {
    const char *size = text(o, key);
    return lumber(*size && !SAME(size, "auto") ? size : fallback);
}
static double frame_plate(Json *p, Json *l, const Faces *known) {
    Faces owned = {0};
    if (!known) {
        owned = detect(p, id(l));
        known = &owned;
    }
    double h = 0;
    for (int j = 0; j < known->edges; j++) {
        Stretch e = known->edge[j];
        if ((e.left < 0) != (e.right < 0))
            h = fmax(h, stretch_height(p, e, true));
    }
    free_faces(&owned);
    return num(l, "elevation") + (h > 0 ? h : number(l, "height", 96));
}
static void web_member(HouseFrame *f, Timber m, V dir, V a, V b, double ya, double yb) {
    if (hypot(dist(a, b), ya - yb) < 3)
        return;
    m.role = "truss-web";
    m.chord = NULL;
    m.label[0] = 0;
    m.span = 0;
    m.plumb = false;
    m.a = here3(a, ya);
    m.b = here3(b, yb);
    m.axis = normalized(normal3(here3(perp(dir), 0), plus(m.b, times(m.a, -1))));
    if (m.axis.y < 0)
        m.axis = times(m.axis, -1);
    frame_add(f, m);
}
static void truss_label(Timber *m, const char *kind, double span, double pitch) {
    m->span = span;
    int total = (int)clamp(round(span), 0, 1e7);
    char rem[12] = {0}, tail[32] = " (drawn)";
    if (total % 12)
        snprintf(rem, sizeof rem, "-%d\"", total % 12);
    if (pitch >= 0)
        snprintf(tail, sizeof tail, ", %g/12", round(pitch * 100) / 100);
    snprintf(m->label, sizeof m->label, "%s, %d'%s span%s", kind, total / 12, rem, tail);
}
typedef struct {
    PitchFrame plane;
    Json *l, *s;
    HouseFrame *f;
    RoofLine *edges;
    int n;
    double plate, spacing;
    bool ridge, fascia;
} RoofLayout;
static RoofLine *roof_end(RoofLayout layout, V q) {
    for (int i = 0; i < layout.n; i++) {
        RoofLine *e = layout.edges + i;
        if (e->plane != layout.plane.o && e->other != layout.plane.o)
            continue;
        V d = sub(e->b, e->a);
        double t = clamp(dot(sub(q, e->a), d) / fmax(.0001, dot(d, d)), 0, 1);
        if (dist(q, interpolate(e->a, e->b, t)) < .05)
            return e;
    }
    return NULL;
}
static double end_cut(RoofLayout layout, RoofLine *e) {
    if (!e)
        return 0;
    if (e->kind == EDGE_RIDGE || e->kind == EDGE_TOP)
        return layout.plane.truss || !layout.ridge ? 0 : .75;
    if (e->kind == EDGE_EAVE)
        return layout.fascia ? 1.5 : 0;
    if (e->kind == EDGE_HIP || e->kind == EDGE_VALLEY)
        return .75 / fmax(.2, fabs(cross(layout.plane.u, unit(sub(e->b, e->a)))));
    return 0;
}
static void tie_rafters(RoofLayout layout, Json *other, double x, double peak) {
    PitchFrame g = layout.plane, partner = pitch_frame(other);
    if (g.slope < 1e-6 || strcmp(id(g.o), id(other)) >= 0)
        return;
    x += 1.5;
    double base = dot(pt(g.o, "baseA"), g.u);
    V a = on_slope(g, x, base);
    double high = rafter_top(g, on_slope(g, x, peak)), rise = high - rafter_top(g, a);
    double y = high - fmax(rise / 3, 16), slope = partner.slope * dot(partner.u, g.u);
    if (rise < 36 || slope > -.0001)
        return;
    double start = base + (y - rafter_top(g, a)) / g.slope,
           finish = base + (y - rafter_top(partner, a)) / slope;
    if (finish - start < 24)
        return;
    y -= 2.75;
    frame_add(layout.f, board(layout.l, g.o, FRAME_ROOF, "collar-tie", lumber("2x6"), on_slope(g, x, start),
                              on_slope(g, x, finish), y, y));
}
static void truss_half(RoofLayout layout, Timber m, Json *other, double x, double low, double peak) {
    PitchFrame g = layout.plane;
    double base = dot(pt(g.o, "baseA"), g.u), bc = layout.plate + m.depth;
    double below = rafter_top(g, on_slope(g, x, base)) - m.depth * g.secant;
    bool raised = below > bc;
    double heel = fmax(fmax(low + 1.5, base), base + (bc - below) / g.slope), run = peak - heel;
    if (run < 24)
        return;
    bool first = !other || strcmp(id(g.o), id(other)) < 0;
    m.a = here3(on_slope(g, x, heel), bc - m.depth * .5);
    m.b = here3(on_slope(g, x, peak), m.a.y);
    m.chord = "bottom";
    m.axis = up;
    m.plumb = false;
    if (first)
        truss_label(&m, other ? "Common truss" : "Mono/jack truss", other ? 2 * run : run, g.slope * 12);
    frame_add(layout.f, m);
    double ab[3][2];
    int n = 0;
    if (raised) {
        ab[n][0] = ab[n][1] = heel + .75;
        n++;
    }
    if (!other) {
        ab[n][0] = ab[n][1] = peak - .75;
        n++;
        if (run > 120) {
            ab[n][0] = peak - .75;
            ab[n][1] = heel + run * .5;
            n++;
        }
    } else if (run <= 96) {
        if (first) {
            ab[n][0] = ab[n][1] = peak;
            n++;
        }
    } else {
        ab[n][0] = heel + 2 * run / 3;
        ab[n][1] = heel + run * .5;
        n++;
        ab[n][0] = heel + 2 * run / 3;
        ab[n][1] = peak - 1;
        n++;
    }
    for (int i = 0; i < n; i++) {
        V a = on_slope(g, x, ab[i][0]), b = on_slope(g, x, ab[i][1]);
        web_member(layout.f, m, g.u, a, b, bc, below + (ab[i][1] - base) * g.slope);
    }
}
static void rafter_interval(RoofLayout layout, double x, double lo, double hi, int index) {
    PitchFrame g = layout.plane;
    RoofLine *e0 = roof_end(layout, on_slope(g, x, lo)), *e1 = roof_end(layout, on_slope(g, x, hi));
    double start = lo + end_cut(layout, e0), end = hi - end_cut(layout, e1);
    if (end - start < 6)
        return;
    Json *other = e1 && e1->kind == EDGE_RIDGE ? (e1->plane == g.o ? e1->other : e1->plane) : NULL;
    if (other && dot(g.u, unit(pt(other, "up"))) > -.5)
        other = NULL;
    const Lumber *stock = g.truss ? specified_size(layout.s, "trussChord", "2x4") : g.stock;
    V a = on_slope(g, x, start), b = on_slope(g, x, end);
    double delta = stock->depth * g.secant * .5;
    Timber m = board(layout.l, g.o, FRAME_ROOF, g.truss ? "truss-chord" : "rafter", stock, a, b,
                     rafter_top(g, a) - delta, rafter_top(g, b) - delta);
    if (g.truss)
        m.chord = "top";
    frame_add(layout.f, m);
    if (index < 0)
        return;
    if (g.truss) {
        if (e0 && e0->kind == EDGE_EAVE)
            truss_half(layout, m, other, x, lo, other ? hi : end);
    } else if (other && index % (int)fmax(1, round(48 / layout.spacing)) == 0 &&
               option(layout.s, "collarTies", true))
        tie_rafters(layout, other, x, hi);
}
static void rafter_line(RoofLayout layout, double x, int index, double target) {
    PitchFrame g = layout.plane;
    V origin = mul(g.t, x);
    Range1 spans[256], cuts[256];
    int n = ring_spans(g.ring, origin, g.u, -1e7, 1e7, spans, COUNT(spans));
    for (int i = 0; i < n && !layout.f->limited; i++) {
        Range1 r = spans[i];
        int k = hole_gaps(roof_openings(g.o), origin, g.u, r.lo, r.hi, 3, cuts, COUNT(cuts));
        double cursor = r.lo;
        for (int j = 0; j <= k; j++) {
            double end = j == k ? r.hi : fmin(cuts[j].lo, r.hi);
            if (end - cursor >= 6)
                rafter_interval(layout, x, cursor, end, index);
            if (j < k)
                cursor = fmax(cursor, cuts[j].hi);
        }
        if (index < 0 && !g.truss && option(layout.s, "lookouts", true) && fabs(target - x) > 7.5) {
            double dx = target > x ? .75 : -.75,
                   spacing = clamp(number(layout.s, "lookoutSpacing", 24), 12, 48);
            for (double y = r.lo + spacing; y < r.hi - 6 && !layout.f->limited; y += spacing) {
                V a = on_slope(g, x + dx, y), b = on_slope(g, target - dx, y);
                double z = rafter_top(g, a) - g.slope * .75 - 1.75;
                frame_add(layout.f, board(layout.l, g.o, FRAME_ROOF, "lookout", lumber("2x4"), a, b, z, z));
            }
        }
    }
}
static void roof_hole_headers(RoofLayout layout) {
    PitchFrame g = layout.plane;
    Json *holes = roof_openings(g.o);
    EACH (holes, i) {
        Json *ring = at(holes, i);
        double sign = polygon_signed_area(ring) > 0 ? -1 : 1;
        EACH (ring, j) {
            V a = xy(at(ring, j)), b = xy(at(ring, (j + 1) % count(ring))), u = unit(sub(b, a));
            if (fabs(dot(u, g.t)) < .9)
                continue;
            for (int k = 0; k < 2; k++) {
                V off = mul(g.u, (dot(perp(u), g.u) > 0 ? 1 : -1) * sign * (.75 + k * 1.5));
                V pa = add(a, off), pb = add(b, off);
                double delta = g.stock->depth * g.secant * .5;
                Timber m = board(layout.l, g.o, FRAME_ROOF, "hole-header", g.stock, pa, pb,
                                 rafter_top(g, pa) - delta, rafter_top(g, pb) - delta);
                m.axis = normalized(here3(mul(g.u, -g.slope), 1));
                frame_add(layout.f, m);
            }
        }
    }
}
static void roof_plane_frame(RoofLayout layout, V reference) {
    PitchFrame g = layout.plane;
    layout.f->sheathing += roof_footprint_area(g.o) * g.secant;
    if (length(g.u) < .9)
        return;
    Range1 across = span_of(g.ring, g.t), run = span_of(g.ring, g.u);
    double a = dot(pt(g.o, "baseA"), g.t), b = dot(pt(g.o, "baseB"), g.t);
    Range1 span = {fmax(fmin(a, b), across.lo), fmin(fmax(a, b), across.hi)};
    if (span.hi - span.lo < 12)
        span = across;
    double ref = flag(layout.s, "roofFramingRef") ? dot(reference, g.t) : span.lo;
    double *positions = resize(NULL, sizeof(double) * 8192);
    int n = layout_positions(span, layout.spacing, 1.5, ref, positions, 8192);
    if (n >= 8192)
        layout.f->limited = true;
    if (n > 0 && span.lo - across.lo > 3)
        rafter_line(layout, across.lo + .75, -1, positions[n > 1 ? 1 : 0]);
    for (int i = 0; i < n && !layout.f->limited; i++)
        rafter_line(layout, positions[i], i, 0);
    if (n > 0 && across.hi - span.hi > 3)
        rafter_line(layout, across.hi - .75, -1, positions[n > 1 ? n - 2 : 0]);
    free(positions);
    roof_hole_headers(layout);
    FrameNote note = {.pos = on_slope(g, (span.hi + span.lo) * .5, (run.lo + run.hi) * .5),
                      .u = g.u,
                      .length = clamp((run.hi - run.lo) * .5, 24, 96),
                      .level = layout.l,
                      .parent = g.o,
                      .group = FRAME_ROOF};
    snprintf(note.label, sizeof note.label, "%s%s @ %g\" O.C.", g.truss ? "Trusses" : g.stock->size,
             g.truss ? "" : " rafters", layout.spacing);
    frame_note(layout.f, note, g.ring);
}
/* Framing follows the pitch of each plane. An exposed diagonal edge
   still needs a hip or valley even with the adjacent plane out of scope. */
static bool slanted(RoofLineKind kind) {
    return kind == EDGE_HIP || kind == EDGE_VALLEY;
}
static bool same_beam(RoofLine *edge, RoofLine line) {
    V u = unit(sub(edge->b, edge->a)), a = sub(line.a, edge->a), b = sub(line.b, edge->a);
    if (edge->kind != line.kind || fabs(cross(u, unit(sub(b, a)))) > .02 || fabs(cross(u, a)) > 2 ||
        fabs(cross(u, b)) > 2)
        return false;
    double len = dist(edge->a, edge->b), x = dot(a, u), y = dot(b, u);
    double lo = fmin(x, y), hi = fmax(x, y);
    if (fmin(len, hi) - fmax(0, lo) <= .5 * fmin(len, hi - lo))
        return false;
    double z = edge->ha, slope = (edge->hb - z) / len;
    if (fabs(z + slope * x - line.ha) > 2 || fabs(z + slope * y - line.hb) > 2)
        return false;
    V base = edge->a;
    if (lo < 0) {
        edge->a = add(base, mul(u, lo));
        edge->ha = z + slope * lo;
    }
    if (hi > len) {
        edge->b = add(base, mul(u, hi));
        edge->hb = z + slope * hi;
    }
    if (edge->plane != line.plane && (!edge->other || dot(pt(edge->plane, "up"), pt(line.plane, "up")) < -.5))
        edge->other = line.plane;
    return true;
}
static int pitch_edges(Json *p, Json *l, RoofLine **result, HouseFrame *f) {
    Json *planes = get(p, "roofPlanes");
    int count0 = 0;
    EACH (planes, i)
        if (is(at(planes, i), "levelId", id(l))) {
            int n = count(get(at(planes, i), "outline"));
            if (n > 16384 - count0) {
                f->limited = true;
                return 0;
            }
            if (n >= 3)
                count0 += n;
        }
    if (!count0)
        return 0;
    RoofLine *all = resize(NULL, (size_t)count0 * 2 * sizeof *all), *beam = all + count0;
    int *shared = resize(NULL, (size_t)count0 * sizeof *shared);
    int n = 0, b = 0;
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (!is(o, "levelId", id(l)) || count(get(o, "outline")) < 3)
            continue;
        PitchFrame g = pitch_frame(o);
        double sign = polygon_signed_area(g.ring) >= 0 ? 1 : -1;
        int start = n;
        EACH (g.ring, j) {
            V a = xy(at(g.ring, j)), end = xy(at(g.ring, (j + 1) % count(g.ring)));
            V dir = unit(sub(end, a)), inside0 = mul(perp(dir), sign);
            double k = dot(inside0, g.u);
            RoofLineKind kind = fabs(dot(dir, g.t)) > .985   ? (k > 0 ? EDGE_EAVE : EDGE_RIDGE)
                                : fabs(dot(dir, g.u)) > .985 ? EDGE_RAKE
                                : k < 0                      ? EDGE_HIP
                                                             : EDGE_VALLEY;
            RoofLine line = {.a = a,
                             .b = end,
                             .plane = o,
                             .kind = kind,
                             .out = mul(inside0, -1),
                             .ha = roof_z(o, a),
                             .hb = roof_z(o, end)};
            shared[n] = -1;
            if ((kind == EDGE_RIDGE || slanted(kind)) && dist(a, end) >= 3) {
                int t = 0;
                while (t < b && !same_beam(beam + t, line))
                    t++;
                if (t == b)
                    beam[b++] = line;
                shared[n] = t;
            }
            all[n++] = line;
        }
        for (int j = start; j < n; j++) {
            RoofLine *e = all + j;
            if (e->kind != EDGE_EAVE || dist(e->a, e->b) < 6)
                continue;
            V dir = unit(sub(e->b, e->a));
            if (fabs(dir.x) < fabs(dir.y)) {
                if (slanted(all[j == start ? n - 1 : j - 1].kind))
                    e->ma = mul(dir, 1.5);
                if (slanted(all[j == n - 1 ? start : j + 1].kind))
                    e->mb = mul(dir, -1.5);
            }
        }
    }
    /* Keep each edge for rafter end cuts. Append one board per seam. */
    for (int i = 0; i < n; i++)
        if (shared[i] >= 0) {
            RoofLine e = beam[shared[i]];
            all[i].other = all[i].plane == e.plane ? e.other : e.plane;
        }
    free(shared);
    *result = all;
    return b;
}
static void frame_roofs(HouseFrame *f, Json *p, Json *l, const Faces *faces) {
    Json *planes = get(p, "roofPlanes"), *s = settings(p), *lines = get(p, "framingLines");
    RoofLayout layout = {.l = l,
                         .s = s,
                         .f = f,
                         .plate = frame_plate(p, l, faces),
                         .spacing = clamp(number(s, "rafterSpacing", 24), 8, 48),
                         .ridge = option(s, "ridgeBoard", true),
                         .fascia = option(s, "subfascia", true)};
    RoofLine *all = NULL;
    int seams = pitch_edges(p, l, &all, f);
    if (!all)
        return;
    int offset = 0;
    V ref = v(0, 0);
    EACH (lines, i) {
        Json *o = at(lines, i);
        if (is(o, "levelId", id(l)) && is(o, "kind", "reference-marker")) {
            ref = pt(o, "a");
            break;
        }
    }
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (!is(o, "levelId", id(l)) || count(get(o, "outline")) < 3 || f->limited)
            continue;
        layout.plane = pitch_frame(o);
        layout.edges = all + offset;
        layout.n = count(layout.plane.ring);
        offset += layout.n;
        roof_plane_frame(layout, ref);
    }
    for (int i = 0; i < offset + seams && !f->limited; i++) {
        RoofLine e = all[i];
        if (i < offset && e.kind != EDGE_EAVE)
            continue;
        double len = dist(e.a, e.b);
        if (len < 3)
            continue;
        PitchFrame g = pitch_frame(e.plane);
        if (e.kind == EDGE_EAVE && layout.fascia && len >= 6) {
            V shift = mul(e.out, -.75);
            double y = rafter_top(g, e.a) - g.stock->depth * .5;
            frame_add(f, board(l, g.o, FRAME_ROOF, "subfascia", g.stock, add(add(e.a, e.ma), shift),
                               add(add(e.b, e.mb), shift), y, y));
            continue;
        }
        bool ridge = e.kind == EDGE_RIDGE || e.kind == EDGE_TOP;
        if (ridge) {
            if (!layout.ridge || (g.truss && (!e.other || is(e.other, "framing", "trusses"))))
                continue;
        } else if (e.kind != EDGE_HIP && e.kind != EDGE_VALLEY)
            continue;
        const Lumber *stock = g.stock >= lumber("2x12") ? lumber("2x12") : g.stock + 1;
        if (ridge)
            while (stock < lumber("2x12") && stock->depth < g.stock->depth * g.secant)
                stock++;
        double drop = stock->depth * hypot(1, (e.hb - e.ha) / len) * .5 + g.drop;
        frame_add(f, board(l, e.plane, FRAME_ROOF,
                           ridge                ? "ridge"
                           : e.kind == EDGE_HIP ? "hip"
                                                : "valley",
                           stock, e.a, e.b, e.ha - drop, e.hb - drop));
    }
    free(all);
}
void auto_frame(HouseFrame *f, Json *p, Json *l, const Faces *faces, int index, unsigned mask) {
    if (mask & FRAME_WALL)
        frame_walls(f, p, l, faces, index);
    if (mask & FRAME_FLOOR)
        platform_frame(f, p, l, faces, index, false);
    if (mask & FRAME_CEILING)
        platform_frame(f, p, l, faces, index, true);
    if (mask & FRAME_ROOF)
        frame_roofs(f, p, l, faces);
}

typedef struct {
    int group;
    double top;
    const Lumber *stock;
} PlatformAt;
static PlatformAt platform_at(Json *p, Json *l, V mid) {
    Json *levels = get(p, "levels"), *above = NULL;
    EACH (levels, i)
        if (at(levels, i) == l) {
            above = at(levels, i + 1);
            break;
        }
    if (above) {
        Faces upper = detect(p, id(above));
        int i = room_at(&upper, mid);
        bool framed = i >= 0 && building_room(p, upper.room + i) &&
                      !SAME(room_kind(app.lib, p, upper.room[i].tag), "open-below");
        free_faces(&upper);
        if (framed) {
            const Lumber *stock = joist_stock(p, above, false);
            double top = num(above, "elevation") - fmin(.75, num(above, "floorThickness") - stock->depth);
            return (PlatformAt){FRAME_FLOOR, top, stock};
        }
    }
    const Lumber *stock = joist_stock(p, l, true);
    Faces faces = detect(p, id(l));
    double h = joist_height(p, l, &faces, room_at(&faces, mid));
    free_faces(&faces);
    return (PlatformAt){FRAME_CEILING, num(l, "elevation") + h + stock->depth, stock};
}
static PitchFrame high_roof(Json *p, V q) {
    Json *planes = get(p, "roofPlanes");
    PitchFrame result = {0};
    double best = -INFINITY;
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (!in_outline(get(o, "outline"), q))
            continue;
        Json *holes = roof_openings(o);
        bool cut = false;
        EACH (holes, k)
            if (in_outline(at(holes, k), q)) {
                cut = true;
                break;
            }
        if (cut)
            continue;
        PitchFrame g = pitch_frame(o);
        double h = rafter_top(g, q);
        if (h > best) {
            best = h;
            result = g;
        }
    }
    return result;
}
static void follow_slope(Json *p, Timber *m, PitchFrame mid) {
    V a = flat(m->a), b = flat(m->b);
    PitchFrame ra = high_roof(p, a), rb = high_roof(p, b);
    if (!ra.o)
        ra = mid;
    if (!rb.o)
        rb = mid;
    if (!ra.o || !rb.o)
        return;
    bool beam = SAME(m->role, "roof-beam");
    m->a.y =
        rafter_top(ra, a) - (beam ? ra.stock->depth * ra.secant + m->depth * .5 : m->depth * ra.secant * .5);
    m->b.y =
        rafter_top(rb, b) - (beam ? rb.stock->depth * rb.secant + m->depth * .5 : m->depth * rb.secant * .5);
    m->axis = beam ? up : normalized(here3(mul(unit(sub(b, a)), m->a.y - m->b.y), dist(a, b)));
    m->plumb = !beam || fabs(m->a.y - m->b.y) > .5;
}
void drawn_timber(Json *p, Timber *m, Json *o) {
    V mid = midpoint(flat(m->a), flat(m->b));
    if (is(o, "follow", "platform")) {
        PlatformAt target = platform_at(p, m->level, mid);
        m->a.y = m->b.y = target.top - m->depth * .5;
        m->axis = up;
        m->group = target.group;
        m->plumb = false;
        if (SAME(m->role, "floor-joist") || SAME(m->role, "ceiling-joist"))
            m->role = m->group == FRAME_FLOOR ? "floor-joist" : "ceiling-joist";
    } else if (is(o, "follow", "roof"))
        follow_slope(p, m, high_roof(p, mid));
}
Json *draw_member(Json *p, Json *l, int kind, V a, V b) {
    if (dist(a, b) < 6)
        return NULL;
    Json *s = settings(p);
    V mid = midpoint(a, b);
    const Lumber *stock = specified_size(s, "generalFramingSize", "2x6");
    const char *role = "general-framing", *follow = NULL;
    int group = FRAME_OTHER, plies = 1;
    double top = num(l, "elevation") + num(l, "height");
    PitchFrame roof = {0};
    if (kind == FRAME_JOIST) {
        PlatformAt target = platform_at(p, l, mid);
        group = target.group;
        stock = target.stock;
        top = target.top;
        role = group == FRAME_FLOOR ? "floor-joist" : "ceiling-joist";
        follow = "platform";
    } else if (kind == FRAME_RAFTER || kind == FRAME_BEAM) {
        roof = high_roof(p, mid);
        if (!roof.o)
            return NULL;
        l = find_id(get(p, "levels"), text(roof.o, "levelId"));
        if (!l)
            return NULL;
        group = FRAME_ROOF;
        follow = "roof";
        role = kind == FRAME_BEAM ? "roof-beam" : "rafter";
        stock = kind == FRAME_BEAM ? specified_size(s, "roofBeamSize", "2x10") : roof.stock;
        if (kind == FRAME_BEAM)
            plies = (int)clamp(number(s, "roofBeamPlies", 2), 1, 4);
    }
    double y = top - stock->depth * .5;
    Timber m = board(l, NULL, group, role, stock, a, b, y, y);
    m.width *= plies;
    if (plies > 1)
        m.plies = plies;
    if (roof.o)
        follow_slope(p, &m, roof);
    Json *o = write_timber(p, &m, NULL);
    if (o && follow)
        setstr(o, "follow", follow);
    return o;
}
static void drawn_floor_truss(HouseFrame *f, Json *p, Json *l, Json *line) {
    V a = pt(line, "a"), b = pt(line, "b"), u = unit(vec(line));
    double len = dist(a, b);
    PlatformAt platform = platform_at(p, l, midpoint(a, b));
    const Lumber *stock = specified_size(line, "size", "2x4");
    double depth = fmax(9.25, platform.stock->depth), top = platform.top;
    Timber m = board(l, NULL, platform.group, "truss-chord", stock, a, b, top - .75, top - .75);
    m.chord = "top";
    m.source = line;
    m.width = m.depth;
    m.depth = 1.5;
    frame_add(f, m);
    m.a.y = m.b.y = top - depth + .75;
    m.chord = "bottom";
    char label[48];
    snprintf(label, sizeof label, "Floor truss, %g\" deep", round(depth * 8) / 8);
    truss_label(&m, label, len, -1);
    frame_add(f, m);
    m.width = 1.5;
    m.depth = 3.5;
    m.size = "2x4";
    double lo = top - depth + 1.5, hi = top - 1.5;
    int panels = (int)clamp(round((len - 3.5) / 24), 2, 8192);
    double step = (len - 3.5) / panels;
    for (int i = 0; i <= panels && !f->limited; i++) {
        V x = add(a, mul(u, 1.75 + i * step));
        if (!i || i == panels)
            web_member(f, m, u, x, x, lo, hi);
        if (i < panels)
            web_member(f, m, u, add(x, mul(u, 1.75)), add(x, mul(u, step - 1.75)), i % 2 ? hi : lo,
                       i % 2 ? lo : hi);
    }
}
static void drawn_roof_truss(HouseFrame *f, Json *p, Json *l, Json *line) {
    V a = pt(line, "a"), b = pt(line, "b"), u = unit(vec(line));
    double len = dist(a, b);
    const Lumber *stock = specified_size(line, "size", specified_size(settings(p), "trussChord", "2x4")->size);
    int n = (int)clamp(ceil(len / 3), 2, 8192), first = 0, last = 0, start = 0;
    double step = len / n, *tops = resize(NULL, (size_t)(n + 1) * sizeof(double));
    for (int i = 0; i <= n; i++) {
        V pos = add(a, mul(u, i * step));
        PitchFrame g = high_roof(p, pos);
        if (!g.o) {
            start = i + 1;
            continue;
        }
        tops[i] = rafter_top(g, pos) - stock->depth * g.secant * .5;
        if (i - start > last - first) {
            first = start;
            last = i;
        }
    }
    if (last - first < 2) {
        free(tops);
        return;
    }
    double plate = frame_plate(p, l, NULL), bc = plate + stock->depth;
    bool girder = is(line, "kind", "girder-truss");
    int plies = girder ? (int)clamp(number(line, "plies", 2), 1, 4) : 1;
    for (int k = 0; k < plies && !f->limited; k++) {
        V base = add(a, mul(perp(u), (k - (plies - 1) * .5) * stock->width));
        Timber m = board(l, NULL, FRAME_ROOF, "truss-chord", stock, add(base, mul(u, first * step)),
                         add(base, mul(u, last * step)), plate + stock->depth * .5, plate + stock->depth * .5);
        m.chord = "bottom";
        m.source = line;
        if (!k) {
            char label[36] = "Roof truss";
            if (girder)
                snprintf(label, sizeof label, "Girder truss, %d-ply", plies);
            truss_label(&m, label, (last - first) * step, -1);
        }
        frame_add(f, m);
        int previous = first;
        for (int i = first; i <= last && !f->limited; i++) {
            if (i > first && i < last && fabs(tops[i + 1] + tops[i - 1] - 2 * tops[i]) <= .03 * step)
                continue;
            V end = add(base, mul(u, i * step));
            if (i == first || i == last || (tops[i] >= tops[i - 1] && tops[i] >= tops[i + 1])) {
                V pos = add(end, mul(u, i == first ? .75 : i == last ? -.75 : 0));
                if (tops[i] - stock->depth * .5 > bc + 2)
                    web_member(f, m, u, pos, pos, bc, tops[i] - stock->depth * .5);
            }
            if (i == first)
                continue;
            V from = add(base, mul(u, previous * step));
            Timber chord = board(l, NULL, FRAME_ROOF, "truss-chord", stock, from, end, tops[previous], tops[i]);
            chord.chord = "top";
            chord.source = line;
            frame_add(f, chord);
            if (dist(from, end) >= 72) {
                bool rising = tops[i] > tops[previous];
                V lo = rising ? from : end, hi = rising ? end : from;
                for (int j = 0; j < 2; j++) {
                    double t = .5 + j / 3., h = fmin(tops[previous], tops[i]) +
                                                t * fabs(tops[previous] - tops[i]) - stock->depth * .5;
                    if (h > bc + 6)
                        web_member(f, m, u, interpolate(lo, hi, (j + 1) / 3.), interpolate(lo, hi, t), bc, h);
                }
            }
            previous = i;
        }
    }
    free(tops);
}
typedef struct {
    double t, y, width, depth;
    int group;
    const char *size;
} BlockPoint;
static int compare_block(const void *a, const void *b) {
    return compare_frame_d(&((const BlockPoint *)a)->t, &((const BlockPoint *)b)->t);
}
static void drawn_blocks(HouseFrame *f, Json *p, Json *l, Json *line) {
    V a = pt(line, "a"), u = unit(vec(line));
    double len = length(vec(line));
    bool stagger = !is(*text(line, "style") ? line : settings(p),
                       *text(line, "style") ? "style" : "blockingStyle", "inline");
    BlockPoint *xs = resize(NULL, (size_t)(f->n + 1) * sizeof(BlockPoint));
    int n = 0;
    for (int i = 0; i < f->n; i++) {
        Timber m = f->items[i];
        if (m.level != l ||
            (!SAME(m.role, "floor-joist") && !SAME(m.role, "ceiling-joist") && !SAME(m.role, "rafter") &&
             !SAME(m.role, "trimmer-joist") && (!m.chord || !SAME(m.chord, "top"))))
            continue;
        V delta = sub(flat(m.a), a), e = sub(flat(m.b), flat(m.a));
        double den = cross(u, e);
        if (fabs(den) < .00001)
            continue;
        double t = cross(delta, e) / den, k = cross(delta, u) / den;
        if (t < -1 || t > len + 1 || k < -.001 || k > 1.001)
            continue;
        xs[n++] = (BlockPoint){t, m.a.y + k * (m.b.y - m.a.y), m.width, m.depth, m.group, m.size};
    }
    qsort(xs, (size_t)n, sizeof *xs, compare_block);
    int index = 0;
    for (int i = 1; i < n && !f->limited; i++) {
        BlockPoint x = xs[i - 1], y = xs[i];
        double start = x.t + x.width * .5, end = y.t - y.width * .5, h = (x.y + y.y) * .5;
        if (end - start < 2 || end - start > 48 || x.group != y.group)
            continue;
        V origin = add(a, mul(perp(u), stagger ? (index++ % 2 ? .75 : -.75) : 0));
        Timber m = board(l, NULL, x.group, "blocking", specified_size(line, "size", x.size),
                         add(origin, mul(u, start)), add(origin, mul(u, end)), h, h);
        m.source = line;
        m.width = 1.5;
        m.depth = fmin(x.depth, y.depth);
        frame_add(f, m);
    }
    free(xs);
}
void manual_frame(HouseFrame *f, Json *p, Json *l) {
    Json *lines = get(p, "framingLines");
    for (int stage = 0; stage < 2 && !f->limited; stage++)
        EACH (lines, i) {
            Json *line = at(lines, i);
            if (!is(line, "levelId", id(l)) || length(vec(line)) < 6)
                continue;
            if (stage) {
                if (is(line, "kind", "blocking"))
                    drawn_blocks(f, p, l, line);
            } else if (length(vec(line)) >= 24) {
                if (is(line, "kind", "floor-truss"))
                    drawn_floor_truss(f, p, l, line);
                else if (is(line, "kind", "roof-truss") || is(line, "kind", "girder-truss"))
                    drawn_roof_truss(f, p, l, line);
            }
            if (f->limited)
                break;
        }
}
