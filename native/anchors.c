#include "desktop.h"

Json *dim_wall_end(Json *w, int end, int side) {
    Json *a = node(OBJECT);
    setstr(a, "k", "wend");
    setstr(a, "w", id(w));
    setstr(a, "end", end ? "b" : "a");
    setnum(a, "side", side);
    return a;
}
Json *dim_wall_face(Json *w, V q, int side) {
    Json *a = node(OBJECT);
    setstr(a, "k", "wpt");
    setstr(a, "w", id(w));
    setnum(a, "s", dot(sub(q, pt(w, "a")), unit(vec(w))));
    setnum(a, "side", side);
    return a;
}
Json *dim_open(Json *o, int side, int mark, double allowance) {
    Json *a = node(OBJECT);
    setstr(a, "k", "open");
    setstr(a, "o", id(o));
    setstr(a, "at", mark < 0 ? "s0" : mark > 0 ? "s1" : "c");
    setnum(a, "side", side);
    if (allowance)
        setnum(a, "d", allowance);
    return a;
}
Json *dim_object(Json *o, double lx, double ly) {
    Json *a = node(OBJECT);
    setstr(a, "k", "obj");
    setstr(a, "o", id(o));
    setnum(a, "lx", lx);
    setnum(a, "ly", ly);
    return a;
}
Json *dim_cad(Json *o, int index) {
    Json *a = node(OBJECT);
    setstr(a, "k", "cad");
    setstr(a, "id", id(o));
    setnum(a, "i", index);
    return a;
}
static V end_point(Json *walls, Json *w, int end, int side) {
    if (!side)
        return pt(w, end ? "b" : "a");
    V c[4];
    outline(walls, w, c);
    return c[side > 0 ? end : 3 - end];
}
typedef struct {
    Json *w;
    int end, side;
    V q;
} WallEnd;
/* Find a terminating branch that actually crosses the measured face of a through wall. */
static WallEnd tee_bound(Json *walls, Json *w, int end, int side, double position) {
    WallEnd out = {0};
    V origin = pt(w, "a"), u = unit(vec(w));
    double span = length(vec(w)), best = 1e16;
    EACH (walls, i) {
        Json *t = at(walls, i);
        if (t == w || !is(t, "levelId", text(w, "levelId")) || is(t, "kind", "divider"))
            continue;
        for (int j = 0; j < 2; j++) {
            V q = pt(t, j ? "b" : "a"), d = sub(q, origin);
            double x = dot(d, u), approach = cross(u, sub(pt(t, j ? "a" : "b"), q));
            if (x <= .5 || x >= span - .5 || fabs(cross(u, d)) > .5 || fabs(approach) < 1e-6 ||
                side * approach < 0)
                continue;
            if ((end ? 1 : -1) * (x - position) < -.01)
                continue;
            int face = side ? (end ? 1 : -1) * (approach < 0 ? -1 : 1) * (j ? -1 : 1) : 0;
            V corner = side ? end_point(walls, t, j, face) : q;
            double distance = (end ? 1 : -1) * (dot(sub(corner, origin), u) - position);
            if (distance >= -.01 && distance < best) {
                best = distance;
                out = (WallEnd){t, j, face, corner};
            }
        }
    }
    return out;
}
/* A continuous run may pass a joint only on the unobstructed side. */
static WallEnd run_end(Json *walls, Json *w, int end, int side) {
    int limit = count(walls) < 500 ? count(walls) : 500;
    for (int pass = 0; pass < limit; pass++) {
        V q = pt(w, end ? "b" : "a"), u = mul(unit(vec(w)), end ? 1 : -1);
        int toward = side * (end ? 1 : -1), next_end = 0;
        Json *next = NULL;
        bool blocked = false;
        EACH (walls, i) {
            Json *t = at(walls, i);
            if (t == w || !is(t, "levelId", text(w, "levelId")) || is(t, "kind", "divider"))
                continue;
            V a = pt(t, "a"), b = pt(t, "b");
            if (dist(q, closest(q, a, b)) > .5)
                continue;
            for (int j = 0; j < 2; j++) {
                V arm = sub(j ? b : a, q);
                if (length(arm) < .5)
                    continue;
                V away = unit(arm);
                if (dot(u, away) > .9999 && !next && (dist(q, j ? a : b) < .5)) {
                    next = t;
                    next_end = j;
                    continue;
                }
                if (!toward || cross(u, away) * toward > 1e-6)
                    blocked = true;
            }
        }
        if (blocked || !next || (side && fabs(num(w, "thickness") - num(next, "thickness")) > .01))
            break;
        w = next;
        end = next_end;
        side = toward * (end ? 1 : -1);
        WallEnd tee = tee_bound(walls, w, end, side, end ? 0 : length(vec(w)));
        if (tee.w)
            return tee;
    }
    return (WallEnd){w, end, side, end_point(walls, w, end, side)};
}
static V face_point(Json *w, double s, int side) {
    return add(along(w, s), mul(perp(unit(vec(w))), side * num(w, "thickness") * .5));
}
static V object_point(Json *o, double lx, double ly) {
    return add(xy(o),
               rotate(v((flag(o, "mirrored") ? -lx : lx) * num(o, "width") * .5, ly * num(o, "depth") * .5),
                      num(o, "rotation")));
}
bool dim_resolve(Json *p, const char *level, Json *a, const V *previous, V *result) {
    if (!a || a->kind != OBJECT)
        return false;
    int side = (int)clamp(num(a, "side"), -1, 1);
    if (is(a, "k", "wend") || is(a, "k", "wpt")) {
        Json *walls = get(p, "walls"), *w = find_id(walls, text(a, "w"));
        if (!w || !is(w, "levelId", level))
            return false;
        if (is(a, "k", "wend")) {
            WallEnd e = run_end(walls, w, is(a, "end", "b"), side);
            *result = add(e.q, pt(a, "off"));
        } else {
            double along0 = previous ? dot(sub(*previous, pt(w, "a")), unit(vec(w))) : num(a, "s");
            *result = face_point(w, along0, side);
        }
    } else if (is(a, "k", "open")) {
        Json *o = find_id(get(p, "openings"), text(a, "o")), *w = host(p, o);
        if (!w || !is(w, "levelId", level))
            return false;
        double mark = is(a, "at", "s0") ? -1 : is(a, "at", "s1") ? 1 : 0;
        *result = face_point(w, num(o, "offset") + mark * (num(o, "width") * .5 + num(a, "d")), side);
    } else if (is(a, "k", "obj")) {
        Json *o = find_id(get(p, "objects"), text(a, "o"));
        if (!o || !is(o, "levelId", level))
            return false;
        *result = object_point(o, num(a, "lx"), num(a, "ly"));
    } else if (is(a, "k", "cad")) {
        Json *o = find_id(get(p, "cadShapes"), id(a)), *pts = get(o, "pts");
        if (!o || !is(o, "levelId", level))
            return false;
        int index = (int)clamp(num(a, "i"), -1, 1e7);
        if (index == 3 && is(o, "kind", "arc") && count(pts) == 3) {
            double sweep;
            if (!arc_geometry(xy(at(pts, 0)), xy(at(pts, 1)), xy(at(pts, 2)), result, &sweep))
                return false;
        } else if (at(pts, index))
            *result = xy(at(pts, index));
        else
            return false;
    } else
        return false;
    return fabs(result->x) < 1e7 && fabs(result->y) < 1e7;
}

void dim_split(Json *p, Json *left, Json *right, double cut) {
    Json *dims = get(p, "dimensions"), *notes = get(p, "annotations");
    EACH (dims, i) {
        Json *a = get(at(dims, i), "anchors");
        EACH (a, j) {
            Json *x = at(a, j);
            if (!is(x, "w", id(left)))
                continue;
            if (is(x, "k", "wend") && is(x, "end", "b"))
                setstr(x, "w", id(right));
            if (is(x, "k", "wpt") && num(x, "s") > cut) {
                setstr(x, "w", id(right));
                setnum(x, "s", num(x, "s") - cut);
            }
        }
    }
    EACH (notes, i) {
        Json *o = at(notes, i), *target = get(o, "target");
        if (!is(o, "kind", "label") || !is(target, "type", "wall") || !is(target, "id", id(left)))
            continue;
        if (dot(sub(pt(o, "tip"), pt(left, "a")), unit(vec(left))) > cut)
            setstr(target, "id", id(right));
    }
}
void dim_transfer(Json *p, Json *from, Json *to, V origin, V axis) {
    Json *dims = get(p, "dimensions"), *notes = get(p, "annotations");
    bool reverse = dot(vec(from), axis) < 0;
    EACH (dims, i) {
        Json *a = get(at(dims, i), "anchors");
        EACH (a, j) {
            Json *x = at(a, j);
            if (is(x, "k", "open") && reverse) {
                Json *o = find_id(get(p, "openings"), text(x, "o"));
                if (!is(o, "wallId", id(from)))
                    continue;
                if (!is(x, "at", "c"))
                    setstr(x, "at", is(x, "at", "s0") ? "s1" : "s0");
            } else if ((is(x, "k", "wpt") || is(x, "k", "wend")) && is(x, "w", id(from))) {
                if (is(x, "k", "wpt"))
                    setnum(x, "s", dot(sub(along(from, num(x, "s")), origin), axis));
                else if (reverse)
                    setstr(x, "end", is(x, "end", "a") ? "b" : "a");
                if (from != to)
                    setstr(x, "w", id(to));
            } else
                continue;
            if (reverse)
                setnum(x, "side", -num(x, "side"));
        }
    }
    if (from != to)
        EACH (notes, i) {
            Json *ref = get(at(notes, i), "target");
            if (is(ref, "type", "wall") && is(ref, "id", id(from)))
                setstr(ref, "id", id(to));
        }
}
static void note_layers(Json *p) {
    Json *sets = get(p, "layerSets");
    if (find_id(sets, "dimensioned"))
        return;
    Json *o = push(sets, node(OBJECT)), *values = put(o, "overrides", node(OBJECT));
    setstr(o, "id", "dimensioned");
    setstr(o, "name", "Dimensioned Plan");
    const char *names[] = {"dimensions", "dimensions-auto", "text", "annotations", "cad", "rooms", "objects"};
    for (int i = 0; i < COUNT(names); i++)
        setbool(values, names[i], i < 5);
}
void normalize_dimensions(Json *p, bool migration) {
    Json *levels = get(p, "levels"), *list = get(p, "dimensions"), *notes = get(p, "annotations");
    if (migration)
        note_layers(p);
    else
        refresh_dimensions(p);
    for (int i = count(list) - 1; i >= 0; i--) {
        Json *d = at(list, i);
        if (!*text(d, "levelId"))
            setstr(d, "levelId", id(at(levels, 0)));
        const char *level = text(d, "levelId");
        if (!find_id(levels, level)) {
            clear_layer(p, d);
            remove_at(list, i);
            continue;
        }
        if (!*text(d, "kind"))
            setstr(d, "kind", "aligned");
        if (!get(d, "offset"))
            setnum(d, "offset", 0);
        if (!get(d, "anchors") || dim_count(d) > DIM_MAX_POINTS)
            continue;
        bool live = false, had = false;
        for (int j = dim_count(d) - 1; j >= 0; j--) {
            Json *a = at(get(d, "anchors"), j);
            if (!a || a->kind != OBJECT)
                continue;
            had = true;
            V prev = dim_point(d, j), q;
            if (dim_resolve(p, level, a, &prev, &q)) {
                live = true;
                if (dist(q, prev) > 1e-8)
                    dim_set_point(d, j, q);
                if (is(a, "k", "wpt")) {
                    Json *w = find_id(get(p, "walls"), text(a, "w"));
                    setnum(a, "s", dot(sub(q, pt(w, "a")), unit(vec(w))));
                }
            } else if (!dim_remove(d, j))
                dim_set_option(d, "anchors", j, NULL);
        }
        if (!live) {
            unset(d, "anchors");
            if (had && flag(d, "auto")) {
                clear_layer(p, d);
                remove_at(list, i);
            }
        }
    }
    for (int i = count(notes) - 1; i >= 0; i--) {
        Json *o = at(notes, i), *ref = get(o, "target");
        if (!*text(o, "levelId"))
            setstr(o, "levelId", id(at(levels, 0)));
        bool orphan = !is(o, "kind", "north") && !find_id(levels, text(o, "levelId"));
        if (is(o, "kind", "label") &&
            (is(ref, "type", "wall") || is(ref, "type", "opening") || is(ref, "type", "object") ||
             is(ref, "type", "cad") || is(ref, "type", "dimension") ||
             (is(ref, "type", "room") && strncmp(id(ref), "auto:", 5)))) {
            if (!label_target(p, o))
                orphan = true;
        }
        if (orphan) {
            clear_layer(p, o);
            remove_at(notes, i);
        }
    }
}
int dim_exterior(Stretch e) {
    if (is(e.wall, "kind", "railing") || is(e.wall, "kind", "deck-railing") || is(e.wall, "kind", "divider") ||
        is(e.wall, "kind", "slab-footing"))
        return 0;
    return (e.right >= 0) - (e.left >= 0);
}
int dim_outside(Faces *f, Json *w, V q) {
    if (f)
        for (int i = 0; i < f->edges; i++) {
            Stretch st = f->edge[i];
            if (st.wall != w || dist(q, closest(q, st.a, st.b)) > .01)
                continue;
            if ((st.left < 0) == (st.right < 0))
                return 0;
            return (st.left < 0 ? 1 : -1) * (dot(vec(w), sub(st.b, st.a)) >= 0 ? 1 : -1);
        }
    return 0;
}
void dim_hit(DimHits *list, V q, Json *owned, bool center) {
    if (list->n >= DIM_MAX_POINTS) {
        drop(owned);
        list->limited = true;
        return;
    }
    if (list->n == list->cap) {
        list->cap = list->cap ? 2 * list->cap : 16;
        list->hits = resize(list->hits, (size_t)list->cap * sizeof *list->hits);
    }
    list->hits[list->n++] = (DimHit){q, owned, center};
}
void free_dim_hits(DimHits *list) {
    for (int i = 0; i < list->n; i++)
        drop(list->hits[i].anchor);
    free(list->hits);
    *list = (DimHits){0};
}
static int hit_position(const void *a, const void *b) {
    const DimHit *x = a, *y = b;
    return x->along < y->along ? -1 : x->along > y->along ? 1 : x->order - y->order;
}
static void sort_hits(DimHits *list, V start, V axis, bool nearest) {
    for (int i = 0; i < list->n; i++) {
        DimHit *h = list->hits + i;
        h->along = dot(sub(h->p, start), axis);
        h->away = fabs(cross(axis, sub(h->p, start)));
        h->order = i;
    }
    if (list->n < 2)
        return;
    qsort(list->hits, (size_t)list->n, sizeof *list->hits, hit_position);
    int n = 0;
    for (int i = 0; i < list->n; i++) {
        DimHit x = list->hits[i];
        if (n && fabs(list->hits[n - 1].along - x.along) < .25) {
            DimHit *old = list->hits + n - 1;
            if ((!old->anchor && x.anchor) ||
                (nearest && is(x.anchor, "k", text(old->anchor, "k")) && x.away < old->away - .01)) {
                drop(old->anchor);
                *old = x;
            } else
                drop(x.anchor);
        } else
            list->hits[n++] = x;
    }
    list->n = n;
}
void dim_sort(DimHits *list, V start, V axis) {
    sort_hits(list, start, axis, true);
}
void dim_sort_auto(DimHits *list, V start, V axis) {
    sort_hits(list, start, axis, false);
}
Json *dim_from_hits(const char *level, DimHit *hits, int n, V axis, V line, const char *tool, bool centers,
                    bool widths) {
    if (n < 2 || n > DIM_MAX_POINTS)
        return NULL;
    Json *d = node(OBJECT);
    setstr(d, "levelId", level);
    setstr(d, "tool", tool);
    if (fabs(axis.y) < 1e-6)
        setstr(d, "kind", "horizontal");
    else if (fabs(axis.x) < 1e-6)
        setstr(d, "kind", "vertical");
    else {
        setstr(d, "kind", "linear");
        if (axis.x < 0)
            axis = mul(axis, -1);
        setnum(d, "dir", atan2(axis.y, axis.x));
    }
    setpt(d, "a", hits[0].p);
    setpt(d, "b", hits[n - 1].p);
    setnum(d, "offset", floor(dot(sub(line, hits[0].p), perp(dim_axis(d))) * 1000 + .5) / 1000);
    if (!widths)
        setbool(d, "wallWidths", false);
    if (SAME(tool, "running"))
        setbool(d, "running", true);
    for (int i = 1; i < n - 1; i++)
        push(ensure(d, "mid", ARRAY), point(hits[i].p));
    for (int i = 0; i < n; i++) {
        if (hits[i].anchor)
            dim_set_option(d, "anchors", i, copy(hits[i].anchor));
        if (centers && hits[i].center)
            setbool(dim_extension(d, i), "center", true);
    }
    return d;
}

Json *dim_end_to_end(Json *p, Faces *faces, Json *w, V q) {
    if (!w)
        return NULL;
    V u = unit(vec(w)), projection = closest(q, pt(w, "a"), pt(w, "b"));
    double s = dot(sub(projection, pt(w, "a")), u);
    int side = dim_outside(faces, w, projection);
    if (!side)
        side = cross(u, sub(q, projection)) < 0 ? -1 : 1;
    Json *walls = get(p, "walls");
    DimHit hits[2] = {0};
    for (int j = 0; j < 2; j++) {
        WallEnd e = tee_bound(walls, w, j, side, s);
        if (!e.w)
            e = run_end(walls, w, j, side);
        hits[j] = (DimHit){e.q, dim_wall_end(e.w, e.end, e.side)};
    }
    Json *d = NULL;
    if (dist(hits[0].p, hits[1].p) >= 1) {
        d = dim_from_hits(text(w, "levelId"), hits, 2, u, add(hits[0].p, mul(perp(u), side * 30)), "end", false,
                          true);
        setstr(d, "kind", "aligned");
        unset(d, "dir");
        setnum(d, "offset", floor(side * 30 * dot(unit(vec(d)), u) + .5));
    }
    drop(hits[0].anchor);
    drop(hits[1].anchor);
    return d;
}
static bool closer(V at0, V q, double *best, V *result) {
    double d = dist(at0, q);
    if (d > *best || *best < 0)
        return false;
    *result = q;
    *best = d - 1e-8;
    return true;
}
static Json *swap_handle(Json *old, Json *next) {
    drop(old);
    return next;
}
Json *dim_snap(Json *p, const char *level, V at0, double radius, V *q) {
    Json *walls = get(p, "walls"), *ops = get(p, "openings"), *objects = get(p, "objects"),
         *shapes = get(p, "cadShapes"), *best = NULL;
    double r = radius;
    *q = at0;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", level))
            continue;
        for (int j = 0; j < 2; j++) {
            if (dist(at0, pt(w, j ? "b" : "a")) > radius + num(w, "thickness") * 8)
                continue;
            for (int side = -1; side <= 1; side++) {
                WallEnd e = run_end(walls, w, j, side);
                if (e.w == w && closer(at0, e.q, &r, q))
                    best = swap_handle(best, dim_wall_end(w, j, side));
            }
        }
    }
    EACH (ops, i) {
        Json *o = at(ops, i), *w = host(p, o);
        if (!is(w, "levelId", level))
            continue;
        for (int side = -1; side <= 1; side++)
            for (int k = -1; k <= 1; k++) {
                V x = face_point(w, num(o, "offset") + k * num(o, "width") * .5, side);
                if (closer(at0, x, &r, q))
                    best = swap_handle(best, dim_open(o, side, k, 0));
            }
    }
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!is(o, "levelId", level))
            continue;
        for (int x = -1; x <= 1; x++)
            for (int y = -1; y <= 1; y++)
                if (closer(at0, object_point(o, x, y), &r, q))
                    best = swap_handle(best, dim_object(o, x, y));
    }
    EACH (shapes, i) {
        Json *o = at(shapes, i), *pts = get(o, "pts");
        if (!is(o, "levelId", level))
            continue;
        EACH (pts, j)
            if (closer(at0, xy(at(pts, j)), &r, q))
                best = swap_handle(best, dim_cad(o, j));
        if (is(o, "kind", "arc") && count(pts) == 3) {
            V c;
            double sweep;
            if (arc_geometry(xy(at(pts, 0)), xy(at(pts, 1)), xy(at(pts, 2)), &c, &sweep) &&
                closer(at0, c, &r, q))
                best = swap_handle(best, dim_cad(o, 3));
        }
    }
    if (best)
        return best;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", level))
            continue;
        V c = closest(at0, pt(w, "a"), pt(w, "b"));
        if (dist(c, at0) > radius + num(w, "thickness") * .5)
            continue;
        for (int side = -1; side <= 1; side++) {
            V x = add(c, mul(perp(unit(vec(w))), side * num(w, "thickness") * .5));
            if (closer(at0, x, &r, q))
                best = swap_handle(best, dim_wall_face(w, x, side));
        }
    }
    return best;
}

typedef struct {
    V a, u;
    double len, reach;
    DimHits hits;
} MeasureLine;
static bool within(MeasureLine *line, V q) {
    double t = dot(sub(q, line->a), line->u);
    return t >= -.5 && t <= line->len + .5;
}
static double across(MeasureLine *line, V q) {
    return cross(line->u, sub(q, line->a));
}
static bool reaches(MeasureLine *line, V a, V b) {
    double ta = across(line, a), tb = across(line, b);
    return fmin(ta, tb) <= line->reach && fmax(ta, tb) >= -line->reach;
}
static void locate_wall(MeasureLine *line, Json *w, Json *opts, V a, V b, int exterior) {
    if (!reaches(line, a, b))
        return;
    V wu = unit(vec(w)), normal = perp(wu);
    double da = dot(sub(a, pt(w, "a")), wu), db = dot(sub(b, pt(w, "a")), wu);
    double from = fmin(da, db), to = fmax(da, db);
    for (int side = -1; side <= 1; side++) {
        if (!side) {
            if (exterior || !flag(opts, "intCenters"))
                continue;
        } else {
            V face = mul(normal, side);
            bool primary = face.x < -.5 || (fabs(face.x) <= .5 && face.y > 0);
            const char *key = exterior ? (side == exterior ? "extPrimary" : "extSecondary")
                                       : (primary ? "intPrimary" : "intSecondary");
            if (!option(opts, key, true))
                continue;
        }
        V base = face_point(w, 0, side);
        double t = clamp(-across(line, base) / cross(line->u, wu), from, to);
        V q = add(base, mul(wu, t));
        if (within(line, q))
            dim_hit(&line->hits, q, dim_wall_face(w, q, side), side == 0);
    }
}
static bool joint(Json *walls, Json *w, V q) {
    EACH (walls, i) {
        Json *t = at(walls, i);
        if (w != t && is(w, "levelId", text(t, "levelId")) && dist(q, closest(q, pt(t, "a"), pt(t, "b"))) < .5)
            return true;
    }
    return false;
}
DimHits locate_dims(Json *p, const char *level, Faces *faces, V a, V b, Json *opts, double reach) {
    MeasureLine m = {a, unit(sub(b, a)), dist(a, b), reach};
    if (m.len < .5)
        return m.hits;
    const double tol = .035, parallel = 1 - .035 * .035;
    Json *walls = get(p, "walls"), *ops = get(p, "openings"), *objs = get(p, "objects"),
         *shapes = get(p, "cadShapes");
    if (!is(opts, "walls", "none")) {
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (!is(w, "levelId", level))
                continue;
            V wu = unit(vec(w));
            double cos0 = fabs(dot(wu, m.u));
            if (cos0 < tol) {
                bool found = false;
                if (faces)
                    for (int j = 0; j < faces->edges; j++) {
                        Stretch st = faces->edge[j];
                        if (st.wall != w)
                            continue;
                        found = true;
                        locate_wall(&m, w, opts, st.a, st.b, dim_exterior(st));
                    }
                if (!found)
                    locate_wall(&m, w, opts, pt(w, "a"), pt(w, "b"), 0);
            } else if (cos0 > parallel && fabs(across(&m, pt(w, "a"))) - num(w, "thickness") * .5 <= reach) {
                int side = cross(wu, sub(a, pt(w, "a"))) >= 0 ? 1 : -1;
                for (int j = 0; j < 2; j++) {
                    if (joint(walls, w, pt(w, j ? "b" : "a")))
                        continue;
                    V q = end_point(walls, w, j, side);
                    if (within(&m, q))
                        dim_hit(&m.hits, q, dim_wall_end(w, j, side), false);
                }
            }
        }
    }
    if (flag(opts, "openings"))
        EACH (ops, i) {
            Json *o = at(ops, i), *w = host(p, o);
            if (!w || !is(w, "levelId", level) || fabs(dot(unit(vec(w)), m.u)) < parallel)
                continue;
            double h = num(w, "thickness") * .5, sc = cross(unit(vec(w)), sub(a, pt(w, "a")));
            if (fabs(across(&m, pt(w, "a"))) - h > reach)
                continue;
            int side = fabs(sc) <= h ? 0 : sc < 0 ? -1 : 1;
            for (int j = -2; j <= 2; j++) {
                double extra = abs(j) == 2 ? 1 : 0;
                int mark = (j > 0) - (j < 0);
                if (!flag(opts, extra ? "openRough" : j ? "openSides" : "openCenters"))
                    continue;
                V q = face_point(w, num(o, "offset") + mark * (num(o, "width") * .5 + extra), side);
                if (within(&m, q))
                    dim_hit(&m.hits, q, dim_open(o, side, mark, extra), !j);
            }
        }
    if (flag(opts, "objects"))
        EACH (objs, i) {
            Json *o = at(objs, i);
            if (!is(o, "levelId", level))
                continue;
            V x = rotate(v(1, 0), num(o, "rotation")), y = perp(x), c = xy(o);
            bool along_x = fabs(dot(x, m.u)) > parallel, along_y = fabs(dot(y, m.u)) > parallel;
            double off = across(&m, c), hx = num(o, "width") * .5, hy = num(o, "depth") * .5;
            if (fabs(off) - fabs(cross(m.u, x)) * hx - fabs(cross(m.u, y)) * hy > reach)
                continue;
            if (flag(opts, "objCenters") && within(&m, c))
                dim_hit(&m.hits, c, dim_object(o, 0, 0), true);
            if (!flag(opts, "objSides") || (!along_x && !along_y))
                continue;
            int side = (off > 0 ? -1 : 1) * (cross(m.u, along_x ? y : x) >= 0 ? 1 : -1);
            for (int j = -1; j <= 1; j += 2) {
                int lx = (along_x ? j : side) * (flag(o, "mirrored") ? -1 : 1), ly = along_x ? side : j;
                V q = object_point(o, lx, ly);
                if (within(&m, q))
                    dim_hit(&m.hits, q, dim_object(o, lx, ly), false);
            }
        }
    if (flag(opts, "cad"))
        EACH (shapes, i) {
            Json *o = at(shapes, i), *pts = get(o, "pts");
            if (!is(o, "levelId", level) || is(o, "kind", "circle"))
                continue;
            EACH (pts, k) {
                V q = xy(at(pts, k));
                if (is(o, "kind", "arc") && k == 1)
                    continue;
                if (flag(opts, "cadEnds") && fabs(across(&m, q)) <= reach && within(&m, q))
                    dim_hit(&m.hits, q, dim_cad(o, k), false);
                if (!flag(opts, "cadLines") || is(o, "kind", "arc") ||
                    (k == count(pts) - 1 && !flag(o, "closed")))
                    continue;
                int j = (k + 1) % count(pts);
                V r = xy(at(pts, j));
                if (dist(q, r) < .25 || fabs(dot(m.u, unit(sub(r, q)))) > tol || !reaches(&m, q, r))
                    continue;
                bool first = fabs(across(&m, q)) <= fabs(across(&m, r));
                if (within(&m, first ? q : r))
                    dim_hit(&m.hits, first ? q : r, dim_cad(o, first ? k : j), false);
            }
        }
    dim_sort(&m.hits, a, m.u);
    return m.hits;
}

/* Resizing a measured run translates the far wall as a unit. Resolve all contacts
   against the old positions, so shared corners are moved exactly once. */
bool resize_dimension(Json *p, Json *d, double target, bool apply) {
    Json *anchors = get(d, "anchors"), *walls = get(p, "walls");
    const char *level = text(d, "levelId");
    if (dim_count(d) != 2 || count(anchors) != 2 || count(walls) > 8192)
        return false;
    V ends[2];
    for (int k = 0; k < 2; k++) {
        Json *a = at(anchors, k), *w = find_id(walls, text(a, "w"));
        if (!w || !is(w, "levelId", level) || !is(a, "k", "wend"))
            return false;
        WallEnd e = run_end(walls, w, is(a, "end", "b"), (int)clamp(num(a, "side"), -1, 1));
        ends[k] = pt(e.w, e.end ? "b" : "a");
    }
    V t = unit(sub(ends[1], ends[0])), u = dim_axis(d);
    double cosine = fabs(dot(t, u)), span = dist(ends[0], ends[1]), value = fabs(dot(vec(d), u));
    if (cosine < .99 || span < 1 || value < 1)
        return false;
    double side = cross(t, sub(pt(d, "a"), ends[0])), covered = 0;
    for (int pass = 0; pass < count(walls) && covered < span - .5; pass++) {
        double limit = covered;
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (!is(w, "levelId", level) || fabs(dot(unit(vec(w)), t)) < .9999)
                continue;
            V a = sub(pt(w, "a"), ends[0]), b = sub(pt(w, "b"), ends[0]);
            if (fabs(cross(a, t)) > .5 || fabs(cross(b, t)) > .5)
                continue;
            if (fmin(dot(a, t), dot(b, t)) <= covered + .5)
                limit = fmax(limit, fmax(dot(a, t), dot(b, t)));
        }
        if (limit <= covered)
            return false;
        covered = limit;
    }
    if (covered < span - .5)
        return false;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", level) || fabs(dot(unit(vec(w)), t)) > .9999)
            continue;
        for (int j = 0; j < 2; j++) {
            V q = sub(pt(w, j ? "b" : "a"), ends[0]);
            if (fabs(cross(t, q)) > .5 || dot(t, q) <= .5 || dot(t, q) >= span - .5)
                continue;
            if (fabs(side) < .01 || side * cross(t, sub(pt(w, j ? "a" : "b"), ends[0])) > 0)
                return false;
        }
    }
    if (!apply)
        return true;
    if (!isfinite(target) || target <= 1 || target > 1e6 || span + (target - value) / cosine < 1)
        return false;
    V move = mul(t, (target - value) / cosine);
    if (length(move) < 1e-7)
        return true;
    int *moved = calloc((size_t)count(walls), sizeof *moved);
    if (!moved)
        return false;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", level) || fabs(dot(unit(vec(w)), t)) > .9999)
            continue;
        if (dist(ends[1], closest(ends[1], pt(w, "a"), pt(w, "b"))) < .5)
            moved[i] = 3;
    }
    for (int pass = 0; pass < count(walls); pass++) {
        bool more = false;
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (moved[i] || !is(w, "levelId", level))
                continue;
            EACH (walls, j) {
                Json *z = at(walls, j);
                if (moved[j] != 3 || fabs(dot(unit(vec(w)), unit(vec(z)))) < .9999)
                    continue;
                if (dist(pt(w, "a"), closest(pt(w, "a"), pt(z, "a"), pt(z, "b"))) < .5 ||
                    dist(pt(w, "b"), closest(pt(w, "b"), pt(z, "a"), pt(z, "b"))) < .5) {
                    moved[i] = 3;
                    more = true;
                    break;
                }
            }
        }
        if (!more)
            break;
    }
    bool ok = true;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (moved[i] == 3 || !is(w, "levelId", level))
            continue;
        for (int j = 0; j < 2; j++) {
            V q = pt(w, j ? "b" : "a");
            bool join = dist(q, ends[1]) < .5;
            if (!join)
                EACH (walls, k) {
                    if (moved[k] != 3)
                        continue;
                    Json *z = at(walls, k);
                    if (dist(q, closest(q, pt(z, "a"), pt(z, "b"))) < .5) {
                        join = true;
                        break;
                    }
                }
            if (join)
                moved[i] |= 1 << j;
        }
        if (moved[i] == 0 || moved[i] == 3)
            continue;
        V after = add(vec(w), mul(move, moved[i] == 1 ? -1 : 1));
        if (dot(after, unit(vec(w))) < 1)
            ok = false;
        Json *ops = get(p, "openings");
        EACH (ops, k) {
            Json *o = at(ops, k);
            if (is(o, "wallId", id(w)) && num(o, "offset") + num(o, "width") * .5 > length(after) + .01)
                ok = false;
        }
    }
    if (ok)
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (moved[i] & 1)
                setpt(w, "a", add(pt(w, "a"), move));
            if (moved[i] & 2)
                setpt(w, "b", add(pt(w, "b"), move));
        }
    free(moved);
    return ok;
}
