#include "desktop.h"

/* Build an entire group first. A limit or invalid floor must leave the existing drawing intact. */
enum { MAX_AUTO_ROWS = 4096, MAX_AUTO_EXTENSIONS = 32768 };
typedef struct {
    Json *p, *style, *loc, *rows;
    const char *level;
    Faces f;
    int points;
    bool limited;
} DimFloor;
static V positive_axis(V u) {
    return u.x < -1e-9 || (fabs(u.x) < 1e-9 && u.y < 0) ? mul(u, -1) : u;
}
static void add_row(DimFloor *f, Json *row) {
    if (!row)
        return;
    f->points += dim_count(row);
    if (f->limited || count(f->rows) >= MAX_AUTO_ROWS || f->points > MAX_AUTO_EXTENSIONS) {
        drop(row);
        f->limited = true;
        return;
    }
    setbool(row, "auto", true);
    setstr(row, "autoKind", is(row, "tool", "auto-exterior") ? "exterior" : "room");
    push(f->rows, row);
}
static Json *corner_ref(DimFloor *f, V q) {
    V snapped;
    Json *a = dim_snap(f->p, f->level, q, .75, &snapped);
    if (is(a, "k", "wend"))
        return a;
    drop(a);
    return NULL;
}
static void dimension_opening_marks(DimFloor *f, DimHits *hits, Stretch edge, int side) {
    if (!flag(f->loc, "openings"))
        return;
    Json *ops = get(f->p, "openings"), *w = edge.wall;
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!is(o, "wallId", id(w)))
            continue;
        V pos = along(w, num(o, "offset"));
        if (dist(pos, closest(pos, edge.a, edge.b)) > .1)
            continue;
        for (int j = -2; j <= 2; j++) {
            double extra = abs(j) == 2 ? 1 : 0;
            int mark = (j > 0) - (j < 0);
            if (!flag(f->loc, extra ? "openRough" : j ? "openSides" : "openCenters"))
                continue;
            Json *a = dim_open(o, side, mark, extra);
            V q;
            if (dim_resolve(f->p, f->level, a, NULL, &q))
                dim_hit(hits, q, a, !mark);
            else
                drop(a);
        }
    }
}
static void junctions(DimFloor *f, DimHits *hits, Stretch st, V axis, V normal) {
    for (int k = 0; k < 2; k++) {
        V q = k ? st.b : st.a, off = mul(normal, num(st.wall, "thickness") * .5);
        for (int j = 0; j < f->f.edges; j++) {
            Stretch e = f->f.edge[j];
            if (e.wall == st.wall || dim_exterior(e))
                continue;
            int end = dist(e.a, q) < .5 ? 0 : dist(e.b, q) < .5 ? 1 : -1;
            if (end < 0 || dot(unit(sub(end ? e.a : e.b, q)), normal) > -.5)
                continue;
            bool terminal = dist(pt(e.wall, end ? "b" : "a"), q) < .5;
            for (int s = -1; s <= 1; s++) {
                if (!s ? !flag(f->loc, "intCenters")
                       : !flag(f->loc, "intPrimary") && !flag(f->loc, "intSecondary"))
                    continue;
                V offset = add(off, mul(axis, s * num(e.wall, "thickness") * .5)), x = add(q, offset);
                Json *end_wall = terminal ? e.wall : st.wall;
                int j0 = terminal ? end : k;
                Json *a = dim_wall_end(end_wall, j0, 0);
                setpt(a, "off", sub(x, pt(end_wall, j0 ? "b" : "a")));
                dim_hit(hits, x, a, !s);
            }
        }
    }
}
static double deck_offset(DimFloor *f, V u, V n, double lo, double hi, double outer) {
    Json *decks = get(f->p, "decks");
    double extra = 0;
    EACH (decks, i) {
        Json *deck = at(decks, i), *pts = get(deck, "pts");
        if (!is(deck, "levelId", f->level) || count(pts) < 3)
            continue;
        double a = 1e12, b = -1e12, c = 1e12, d = -1e12;
        EACH (pts, k) {
            V q = xy(at(pts, k));
            double x = dot(q, u), y = dot(q, n);
            a = fmin(a, x);
            b = fmax(b, x);
            c = fmin(c, y);
            d = fmax(d, y);
        }
        if (b > lo + 1 && a < hi - 1 && c < outer + 24 && d > outer + 1)
            extra = fmax(extra, d - outer);
    }
    return extra;
}
static bool same_row(DimHits *a, DimHits *b, V u) {
    if (a->n != b->n)
        return false;
    for (int i = 0; i < a->n; i++)
        if (fabs(dot(sub(a->hits[i].p, b->hits[i].p), u)) >= .25)
            return false;
    return true;
}
typedef struct {
    V a, b, n;
    double ext;
    bool used;
} Facade;
static int outward_order(const void *a, const void *b) {
    const Facade *x = a, *y = b;
    return x->ext > y->ext ? -1 : x->ext < y->ext ? 1 : 0;
}
static void exterior_row(DimFloor *f, DimHits *hits, V u, V n, double base) {
    if (hits->limited) {
        f->limited = true;
        return;
    }
    Json *row = dim_from_hits(f->level, hits->hits, hits->n, u, mul(n, base), "auto-exterior", false, true);
    add_row(f, row);
}

static bool on_facade(Facade *set, int count0, V x) {
    for (int i = 0; i < count0; i++)
        if (dist(x, closest(x, set[i].a, set[i].b)) < .75)
            return true;
    return false;
}
static void exterior_side(DimFloor *f, Json *ring, Facade *set, int count0, V n, bool principal) {
    V u = positive_axis(perp(n)), lo = xy(at(ring, 0)), hi = lo;
    double extent = -1e12, reach = fmax(0, number(f->style, "extReach", 120));
    EACH (ring, i) {
        V x = xy(at(ring, i));
        extent = fmax(extent, dot(x, n));
        double a = dot(sub(x, lo), u), b = dot(sub(x, hi), u);
        if (a < -.25 || (fabs(a) < .25 && dot(sub(x, lo), n) > 0))
            lo = x;
        if (b > .25 || (fabs(b) < .25 && dot(sub(x, hi), n) > 0))
            hi = x;
    }
    double pushout = deck_offset(f, u, n, dot(lo, u), dot(hi, u), extent);
    qsort(set, (size_t)count0, sizeof *set, outward_order);
    for (int i = 0; i < count0 && !f->limited;) {
        int end = i + 1;
        while (end < count0 && set[i].ext - set[end].ext <= reach + .5)
            end++;
        double base =
            (i ? set[i].ext : fmax(extent, set[i].ext) + pushout) + number(f->style, "firstOffset", 40);
        bool overall = option(f->style, "overall", true), inner = option(f->style, "inner", true);
        DimHits corners = {0}, openings = {0}, all = {0};
        for (int k = i; k < end; k++) {
            dim_hit(&corners, set[k].a, corner_ref(f, set[k].a), false);
            dim_hit(&corners, set[k].b, corner_ref(f, set[k].b), false);
        }
        for (int j = 0; j < f->f.edges; j++) {
            Stretch st = f->f.edge[j];
            int side = dim_exterior(st);
            if (!side)
                continue;
            V outward = mul(perp(unit(vec(st.wall))), side);
            if (dot(n, outward) < .9998)
                continue;
            V face = add(mul(add(st.a, st.b), .5), mul(outward, num(st.wall, "thickness") * .5));
            if (!on_facade(set + i, end - i, face))
                continue;
            junctions(f, &corners, st, u, n);
            dimension_opening_marks(f, &openings, st, side);
        }
        V origin = mul(n, base);
        dim_sort_auto(&corners, origin, u);
        if (openings.n) {
            for (int k = 0; k < corners.n; k++) {
                DimHit *h = &corners.hits[k];
                dim_hit(&openings, h->p, copy(h->anchor), h->center);
            }
            dim_sort_auto(&openings, origin, u);
        }
        if (!i && principal && overall) {
            dim_hit(&all, lo, corner_ref(f, lo), false);
            dim_hit(&all, hi, corner_ref(f, hi), false);
        }
        double sep = number(f->style, "separation", 20);
        if (inner && openings.n && !same_row(&openings, &corners, u)) {
            exterior_row(f, &openings, u, n, base);
            base += sep;
        }
        if ((inner && !same_row(&corners, &all, u)) || (!inner && !i && !principal && overall)) {
            exterior_row(f, &corners, u, n, base);
            base += sep;
        }
        if (all.n)
            exterior_row(f, &all, u, n, base);
        free_dim_hits(&all);
        free_dim_hits(&openings);
        free_dim_hits(&corners);
        i = end;
    }
}
static bool straight_side(Json *a, Json *b, Json *c) {
    V first = unit(sub(xy(b), xy(a))), next = unit(sub(xy(c), xy(b)));
    return fabs(cross(first, next)) < 1e-4 && dot(first, next) > 0;
}
static void clean_boundary(Json *ring) {
    /* Compact collinear stretches in place, including across the start. */
    int n = 0;
    for (int i = 0; i < count(ring); i++) {
        Json *q = at(ring, i);
        if (n > 0 && dist(xy(at(ring, n - 1)), xy(q)) < .05) {
            drop(q);
            continue;
        }
        while (n > 1 && straight_side(at(ring, n - 2), at(ring, n - 1), q))
            drop(at(ring, --n));
        ring->child[n++] = q;
    }
    ring->n = n;
    while ((n = count(ring)) > 3) {
        if (dist(xy(at(ring, n - 1)), xy(at(ring, 0))) < .05 ||
            straight_side(at(ring, n - 2), at(ring, n - 1), at(ring, 0)))
            remove_at(ring, n - 1);
        else if (straight_side(at(ring, n - 1), at(ring, 0), at(ring, 1)))
            remove_at(ring, 0);
        else
            break;
    }
}
static void exterior_polygon(DimFloor *f, Json *ring) {
    clean_boundary(ring);
    int m = count(ring);
    if (m < 3 || fabs(polygon_signed_area(ring)) < number(f->style, "minArea", 144))
        return;
    Facade *edges = calloc((size_t)m, sizeof *edges), *set = calloc((size_t)m, sizeof *set);
    if (!edges || !set) {
        free(edges);
        free(set);
        f->limited = true;
        return;
    }
    V main_axis = {0};
    double longest = 0;
    for (int i = 0; i < m; i++) {
        V a = xy(at(ring, i)), b = xy(at(ring, (i + 1) % m)), n = perp(unit(sub(a, b)));
        if (dist(a, b) > longest) {
            longest = dist(a, b);
            main_axis = n;
        }
        edges[i] = (Facade){a, b, n, dot(a, n)};
    }
    for (int i = 0; i < m && !f->limited; i++) {
        if (edges[i].used)
            continue;
        V n = edges[i].n;
        int count0 = 0;
        for (int j = i; j < m; j++)
            if (!edges[j].used && dot(edges[j].n, n) > .9998) {
                edges[j].used = true;
                set[count0] = edges[j];
                set[count0++].ext = dot(edges[j].a, n);
            }
        bool principal = fabs(cross(main_axis, n)) < .01 || fabs(dot(main_axis, n)) < .01;
        exterior_side(f, ring, set, count0, n, principal);
    }
    free(edges);
    free(set);
}

static Json *room_hit(Faces *faces, Room *r, V q, V dir, V *result) {
    int edge = -1;
    double best = 1e16;
    for (int i = 0; i < r->n; i++) {
        V a = r->p[i], b = r->p[(i + 1) % r->n], d = sub(b, a);
        double det = cross(dir, d);
        if (fabs(det) < 1e-8)
            continue;
        V diff = sub(a, q);
        double t = cross(diff, d) / det, s = cross(diff, dir) / det;
        if (t > 1e-6 && t < best && s >= -1e-6 && s <= 1 + 1e-6) {
            best = t;
            edge = i;
        }
    }
    if (edge < 0)
        return NULL;
    *result = add(q, mul(dir, best));
    int index = r->edges[edge];
    return dim_wall_face(faces->edge[index / 2].wall, *result, (index & 1) ? -1 : 1);
}
Json *room_span_dim(const char *level, Faces *faces, int room, V q, V u) {
    if (!faces || room < 0 || room >= faces->n)
        return NULL;
    Room *r = faces->room + room;
    if (!inside(q, r->p, r->n))
        return NULL;
    DimHit hits[2] = {0};
    for (int j = 0; j < 2; j++)
        hits[j].anchor = room_hit(faces, r, q, mul(u, j ? 1 : -1), &hits[j].p);
    Json *row =
        hits[0].anchor && hits[1].anchor ? dim_from_hits(level, hits, 2, u, q, "interior", false, false) : NULL;
    drop(hits[0].anchor);
    drop(hits[1].anchor);
    return row;
}
static bool duplicate_room_row(DimFloor *f, int first, DimHits *hits, V u) {
    for (int j = first; j < count(f->rows); j++) {
        Json *d = at(f->rows, j);
        if (dim_count(d) != hits->n || fabs(dot(dim_axis(d), u)) < .9999)
            continue;
        int k = 0;
        for (; k < hits->n; k++)
            if (fabs(dot(sub(dim_point(d, k), hits->hits[k].p), u)) > .05)
                break;
        if (k == hits->n)
            return true;
    }
    return false;
}
static Json *room_ref(DimFloor *f, Room *r, int first, int count0, V q) {
    Json *fallback = NULL;
    Json *walls = get(f->p, "walls");
    /* Anchor to an end on the measured run. An unrelated corner can
       coincide here when a wall changes thickness partway along. */
    for (int i = 0; i < count0; i++) {
        int k = r->edges[(first + i) % r->n], side = k & 1 ? -1 : 1;
        Json *w = f->f.edge[k / 2].wall;
        if (!fallback)
            fallback = dim_wall_face(w, q, side);
        for (int j = 0; j < 2; j++) {
            Json *ref = dim_wall_end(w, j, side);
            V x;
            if (dim_resolve(f->p, f->level, ref, NULL, &x) && dist(q, x) < .75) {
                drop(fallback);
                return ref;
            }
            drop(ref);
        }
    }
    for (int i = 0; i < count0; i++) {
        int k = r->edges[(first + i) % r->n];
        Json *host0 = f->f.edge[k / 2].wall;
        V a = pt(host0, "a"), b = pt(host0, "b");
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (w == host0 || !is(w, "levelId", f->level))
                continue;
            for (int end = 0; end < 2; end++) {
                V p = pt(w, end ? "b" : "a");
                if (dist(p, a) <= .5 || dist(p, b) <= .5 || dist(p, closest(p, a, b)) > .5 ||
                    dist(q, p) > 8 * fmax(num(w, "thickness"), num(host0, "thickness")) + .75)
                    continue;
                for (int side = 1; side >= -1; side -= 2) {
                    Json *ref = dim_wall_end(w, end, side);
                    V x;
                    if (dim_resolve(f->p, f->level, ref, NULL, &x) && dist(q, x) < .75) {
                        drop(fallback);
                        return ref;
                    }
                    drop(ref);
                }
            }
        }
    }
    return fallback;
}
static void room_run(DimFloor *f, Room *r, int first, int count0, int prior) {
    V a = r->p[first], b = r->p[(first + count0) % r->n];
    if (dist(a, b) < 24)
        return;
    V dir = unit(sub(b, a)), u = positive_axis(dir), inward = perp(dir), mid = mul(add(a, b), .5);
    if (!inside(add(mid, inward), r->p, r->n))
        inward = mul(inward, -1);
    double depth = 0;
    for (int i = 0; i < r->n; i++)
        depth = fmax(depth, dot(sub(r->p[i], a), inward));
    double offset = number(f->style, "roomOffset", 18), off = fmin(offset, depth * .25),
           size = number(f->style, "textSize", 6);
    bool outside = is(f->style, "roomLinePos", "outside");
    const char *name = text(r->tag, "name");
    double hw = fmax(15 * 3.6, (double)strlen(name) * 5.4) * .5 + 2, hh = (*name ? 21 : 12) * .675 + 1;
    double along0 = fabs(u.x) * hw + fabs(u.y) * hh, across = fabs(inward.x) * hw + fabs(inward.y) * hh;
    if (!outside && fabs(dot(sub(r->label, mid), u)) < dist(a, b) * .5 + along0) {
        double avail = dot(sub(r->label, a), inward) - across - 3;
        off = fmin(off, fmax(size * 1.5, avail));
    }
    V line = add(a, mul(inward, outside ? -offset : off));
    DimHits hits = {0};
    for (int i = 0; i < count0; i++) {
        int k = r->edges[(first + i) % r->n], side = (k & 1) ? -1 : 1;
        Stretch e = f->f.edge[k / 2];
        if (i == 0)
            dim_hit(&hits, a, room_ref(f, r, first, count0, a), false);
        if (i == count0 - 1)
            dim_hit(&hits, b, room_ref(f, r, first, count0, b), false);
        dimension_opening_marks(f, &hits, e, side);
    }
    dim_sort_auto(&hits, line, u);
    if (hits.limited)
        f->limited = true;
    if (hits.n >= 2 && !duplicate_room_row(f, prior, &hits, u)) {
        Json *d = dim_from_hits(f->level, hits.hits, hits.n, u, line, "auto-room", false, false);
        setpt(d, "autoAt", r->label);
        char buf[256];
        format_utf8(buf, sizeof buf, "auto:%.200s:%.0f,%.0f", f->level, floor(r->label.x + .5),
                    floor(r->label.y + .5));
        setstr(d, "autoRoom", *id(r->tag) ? id(r->tag) : buf);
        if (!is(f->style, "textPos", "centered")) {
            V up = mul(perp(u), fabs(u.x) < 1e-9 ? 1 : -1);
            setstr(d, "textPos", dot(up, inward) < 0 ? "above" : "below");
        }
        add_row(f, d);
    }
    free_dim_hits(&hits);
}
static void room_rows(DimFloor *f, Room *r) {
    if (r->n < 3)
        return;
    int prior = count(f->rows);
    for (int i = 0; i < r->n && !f->limited; i++) {
        V a = r->p[i], u = unit(sub(r->p[(i + 1) % r->n], a)),
          before = unit(sub(a, r->p[(i + r->n - 1) % r->n]));
        if (dot(u, before) > .999999)
            continue;
        int n = 1;
        while (n < r->n) {
            V d = sub(r->p[(i + n + 1) % r->n], r->p[(i + n) % r->n]);
            if (dot(u, unit(d)) <= .999999)
                break;
            n++;
        }
        room_run(f, r, i, n, prior);
        i += n - 1;
    }
}
static bool *requested_rooms(Faces *fac, Json *where) {
    if (!where || !fac->n)
        return NULL;
    bool *active = resize(NULL, (size_t)fac->n * sizeof *active);
    memset(active, 0, (size_t)fac->n * sizeof *active);
    EACH (where, i) {
        Json *q = at(where, i);
        const char *tag = text(q, "room");
        int n = -1;
        /* A moved room can leave its old label inside another room. Follow
           a surviving tag first, then fall back to the innermost room. */
        if (*tag)
            for (int k = 0; k < fac->n; k++)
                if (SAME(id(fac->room[k].tag), tag)) {
                    n = k;
                    break;
                }
        if (n < 0)
            n = room_at(fac, xy(q));
        if (n >= 0)
            active[n] = true;
    }
    return active;
}
static bool room_target(Json *d, Json *where, Json *generated) {
    if (get(generated, text(d, "autoRoom")))
        return true;
    if (get(d, "autoAt"))
        EACH (where, i)
            if (dist(xy(at(where, i)), pt(d, "autoAt")) < 1)
                return true;
    return false;
}

static void signature(Json *p, const char *level, bool rooms, char key[256], char stamp[32]) {
    format_utf8(key, 256, "%.240s:%s", level, rooms ? "room" : "ext");
    const char *sets[] = {"walls", "openings", "decks", "roomTags"};
    const char *fields[] = {"id",     "a",     "b",   "thickness", "noRoomDef", "kind", "wallId",
                            "offset", "width", "pts", "name",      "type",      "at"};
    uint64_t h = 0;
    for (int j = 0; j < COUNT(sets); j++) {
        Json *list = get(p, sets[j]);
        EACH (list, i) {
            Json *o = at(list, i);
            if (!is(j == 1 ? host(p, o) : o, "levelId", level))
                continue;
            for (int k = 0; k < COUNT(fields); k++)
                h = json_stamp(h, get(o, fields[k]));
        }
    }
    Json *s = get(settings(p), "dimStyle");
    const char *options[] = {"firstOffset", "separation",  "extReach",    "overall",  "inner",  "minArea",
                             "roomOffset",  "roomLinePos", "roomMinArea", "textSize", "textPos"};
    for (int i = 0; i < COUNT(options); i++)
        h = json_stamp(h, get(s, options[i]));
    h = json_stamp(h, property(s, rooms ? "locate.autoRoom" : "locate.autoExterior"));
    snprintf(stamp, 32, "%llx", (unsigned long long)h);
}
static int generate(Json *p, const char *level, bool rooms, Json *where, bool replace_all) {
    if (!find_id(get(p, "levels"), level))
        return -1;
    Json *rings = rooms ? NULL : node(ARRAY);
    DimFloor f = {.p = p,
                  .level = level,
                  .style = dim_defaults(p),
                  .rows = node(ARRAY),
                  .f = detect_boundaries(p, level, rings)};
    f.loc = property(f.style, rooms ? "locate.autoRoom" : "locate.autoExterior");
    f.limited = f.f.limited;
    if (rooms) {
        bool *active = requested_rooms(&f.f, where);
        for (int i = 0; i < f.f.n && !f.limited; i++) {
            Room *r = &f.f.room[i];
            if (active ? !active[i] : r->area < number(f.style, "roomMinArea", 2880))
                continue;
            room_rows(&f, r);
        }
        free(active);
    } else {
        EACH (rings, i)
            if (!f.limited)
                exterior_polygon(&f, at(rings, i));
        drop(rings);
    }
    int n = f.limited ? -1 : count(f.rows);
    if (!f.limited) {
        Json *list = get(p, "dimensions");
        Json *generated = rooms && !replace_all ? node(OBJECT) : NULL;
        if (generated)
            EACH (f.rows, k)
                setbool(generated, text(at(f.rows, k), "autoRoom"), true);
        for (int i = count(list) - 1; i >= 0; i--) {
            Json *d = at(list, i);
            if (!flag(d, "auto") || !is(d, "levelId", level))
                continue;
            if (rooms) {
                if (!is(d, "autoKind", "room") && ((replace_all && where) || !is(d, "autoKind", "interior")))
                    continue;
                if (!replace_all && !room_target(d, where, generated))
                    continue;
            } else if (!is(d, "autoKind", "exterior") && !is(d, "tool", "auto-exterior"))
                continue;
            clear_layer(p, d);
            remove_at(list, i);
        }
        drop(generated);
        EACH (f.rows, i)
            merge_fields(create(p, "dimensions", level), at(f.rows, i));
        char key[256], stamp[32];
        signature(p, level, rooms, key, stamp);
        setstr(ensure(settings(p), "autoDimSig", OBJECT), key, stamp);
    }
    free_faces(&f.f);
    drop(f.rows);
    drop(f.style);
    return n;
}
int auto_dimensions(Json *p, const char *level, bool rooms, Json *where) {
    return generate(p, level, rooms, where, !where);
}
void refresh_dimensions(Json *p) {
    Json *list = get(p, "dimensions"), *s = get(settings(p), "dimStyle"), *levels = get(p, "levels"),
         *sig = get(settings(p), "autoDimSig");
    if (!count(list) && !count(sig))
        return;
    for (int j = count(sig) - 1; j >= 0; j--) {
        Json *field = at(sig, j);
        bool keep = false;
        if (field->key)
            EACH (levels, k) {
                char key[256];
                format_utf8(key, sizeof key, "%.240s:", id(at(levels, k)));
                if (!strncmp(field->key, key, strlen(key))) {
                    keep = true;
                    break;
                }
            }
        if (!keep)
            remove_at(sig, j);
    }
    EACH (levels, i) {
        const char *level = id(at(levels, i));
        for (int type = 0; type < 2; type++) {
            if (!option(s, type ? "roomAutoRefresh" : "autoRefresh", true))
                continue;
            bool has = false;
            Json *points = type ? node(ARRAY) : NULL;
            EACH (list, j) {
                Json *d = at(list, j);
                if (!flag(d, "auto") || !is(d, "levelId", level) ||
                    !is(d, "autoKind", type ? "room" : "exterior"))
                    continue;
                if (!type) {
                    has = true;
                    break;
                }
                if (!get(d, "autoAt"))
                    continue;
                has = true;
                bool seen = false;
                EACH (points, k)
                    if (dist(xy(at(points, k)), pt(d, "autoAt")) < 1) {
                        seen = true;
                        break;
                    }
                if (!seen && count(points) < MAX_AUTO_ROWS) {
                    Json *q = push(points, point(pt(d, "autoAt")));
                    setstr(q, "room", text(d, "autoRoom"));
                }
            }
            if (has) {
                char key[256], stamp[32];
                signature(p, level, type != 0, key, stamp);
                if (!is(get(settings(p), "autoDimSig"), key, stamp))
                    generate(p, level, type != 0, points, true);
            }
            drop(points);
        }
    }
}
