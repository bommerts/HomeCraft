#include "desktop.h"

/* Directed boundaries keep the covered part of a level on their left. */
typedef struct {
    V a, b;
    Json *wall, *line;
    bool upper, gable, used;
    double line_depth, bearing;
} Border;
typedef struct {
    Border edge[ROOF_EDGES * 2];
    int n;
    bool overflow;
} Boundary;
static V rounded_point(V p) {
    return v(round(p.x * 1e4) / 1e4, round(p.y * 1e4) / 1e4);
}
static V center_of(V a, V b) {
    return mul(add(a, b), .5);
}
static V edge_dir(Border e) {
    return unit(sub(e.b, e.a));
}
static bool line_cross(V p, V u, V q, V d, V *result) {
    double det = cross(u, d);
    if (fabs(det) < 1e-9)
        return false;
    *result = add(p, mul(u, cross(sub(q, p), d) / det));
    return isfinite(result->x + result->y);
}
static void add_edge(Boundary *set, Border edge) {
    if (dist(edge.a, edge.b) < .001)
        return;
    if (set->n >= COUNT(set->edge)) {
        set->overflow = true;
        return;
    }
    set->edge[set->n++] = edge;
}
static int next_loop(Boundary *set, int start, Border *out) {
    int current = start, n = 0;
    for (;;) {
        if (current < 0 || n >= ROOF_EDGES)
            return -1;
        Border *e = set->edge + current;
        out[n++] = *e;
        e->used = true;
        if (dist(e->b, out[0].a) < .02)
            return n;
        current = -1;
        double best = -10;
        for (int j = 0; j < set->n; j++) {
            Border t = set->edge[j];
            if (t.used || dist(e->b, t.a) > .02)
                continue;
            V d = edge_dir(*e), v0 = edge_dir(t);
            double angle = atan2(cross(d, v0), dot(d, v0));
            if (angle > best) {
                best = angle;
                current = j;
            }
        }
    }
}
static bool covered_room(Json *p, Faces *f, int i, bool upper) {
    if (i < 0)
        return false;
    Json *tag = f->room[i].tag;
    return upper || option(tag, "roofOver", !SAME(room_kind(app.lib, p, tag), "exterior"));
}
static V border_corner(Border prev, Border cur) {
    V d = edge_dir(prev), e = edge_dir(cur);
    V a = sub(prev.b, mul(perp(d), num(prev.wall, "thickness") * .5)),
      b = sub(cur.a, mul(perp(e), num(cur.wall, "thickness") * .5));
    V out;
    return line_cross(a, d, b, e, &out) && dist(out, b) < 1200 ? out : b;
}
static bool footprint_borders(Json *p, Json *level, bool upper, Boundary *all) {
    if (!level)
        return true;
    Faces f = detect(p, id(level));
    if (f.limited) {
        free_faces(&f);
        return false;
    }
    Boundary *raw = calloc(1, sizeof(Boundary));
    if (!raw) {
        free_faces(&f);
        return false;
    }
    for (int i = 0; i < f.edges; i++) {
        Stretch e = f.edge[i];
        bool l = covered_room(p, &f, e.left, upper), r = covered_room(p, &f, e.right, upper);
        if (l != r) {
            /* A roof edge bears on the start of the wall stretch. Keep that
               height when mitering, clipping and joining adjacent eaves. */
            double h = wall_top(e.wall, dist(pt(e.wall, "a"), e.a));
            add_edge(raw, (Border){.a = l ? e.a : e.b,
                                   .b = l ? e.b : e.a,
                                   .wall = e.wall,
                                   .upper = upper,
                                   .bearing = round(h * 1000) / 1000});
        }
    }
    free_faces(&f);
    Border *loop = resize(NULL, sizeof(Border) * ROOF_EDGES);
    for (int i = 0; i < raw->n; i++) {
        if (raw->edge[i].used)
            continue;
        int n = next_loop(raw, i, loop);
        if (n < 3) {
            raw->overflow = true;
            break;
        }
        /* The room walker starts its outside face at the end of the
           first stretch. This also fixes ties along a multi-piece eave. */
        int first = dot(edge_dir(loop[0]), vec(loop[0].wall)) > 0 ? 1 : 0;
        for (int k = 0; k < n; k++) {
            int j = (k + first) % n;
            Border e = loop[j];
            e.a = border_corner(loop[(j + n - 1) % n], loop[j]);
            e.b = border_corner(loop[j], loop[(j + 1) % n]);
            add_edge(all, e);
        }
    }
    bool ok = !raw->overflow && !all->overflow;
    free(loop);
    free(raw);
    return ok;
}
static void gable_bumps(Json *p, Json *level, Boundary *all) {
    Json *lines = get(p, "gableLines");
    int original = all->n;
    EACH (lines, i) {
        Json *line = at(lines, i);
        if (!is(line, "levelId", id(level)))
            continue;
        V a = pt(line, "a"), b = pt(line, "b"), center = center_of(a, b), u = unit(sub(b, a));
        Border *hit = NULL;
        double best = 120.01;
        bool alcove = false;
        for (int j = 0; j < original; j++) {
            Border *e = all->edge + j;
            V d = edge_dir(*e);
            if (e->upper || fabs(cross(d, u)) > .02)
                continue;
            double x = dot(sub(a, e->a), d), y = dot(sub(b, e->a), d);
            double height = -dot(sub(center, e->a), perp(d));
            double overlap = fmin(dist(e->a, e->b), fmax(x, y)) - fmax(0, fmin(x, y));
            if (fabs(height) <= .5 && overlap > -1)
                alcove = true;
            if (overlap < 6 || height <= .5 || height > 120 || height >= best)
                continue;
            best = height;
            hit = e;
        }
        if (!hit || dist(a, b) < 12)
            continue;
        V d = edge_dir(*hit), up = perp(d);
        // Preserve the entire drawn gable, even where it projects past
        // the corner. The footprint union removes the shared back edge.
        V left = dot(d, u) > 0 ? a : b, right = dot(d, u) > 0 ? b : a;
        V q[] = {add(left, mul(up, best)), left, right, add(right, mul(up, best))};
        double h = hit->bearing > 0 ? hit->bearing : num(level, "height");
        for (int k = 0; k < 4; k++)
            add_edge(all, (Border){.a = q[k],
                                   .b = q[(k + 1) % 4],
                                   .line = k == 3 ? NULL : line,
                                   .gable = k == 1 && !alcove,
                                   .line_depth = best,
                                   .bearing = h});
    }
}
static bool region_inside(Boundary *all, V q) {
    int winding[2] = {0};
    for (int i = 0; i < all->n; i++) {
        Border e = all->edge[i];
        if ((e.a.y > q.y) == (e.b.y > q.y))
            continue;
        if (e.a.x + (q.y - e.a.y) * (e.b.x - e.a.x) / (e.b.y - e.a.y) > q.x)
            winding[e.upper ? 1 : 0] += e.b.y > e.a.y ? 1 : -1;
    }
    return winding[0] > 0 && !winding[1];
}
static int sort_number(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
// Split a lower footprint at every contact with the story above. Only
// intervals with room for a roof on exactly one side remain.
static bool difference(Boundary *all, Boundary *result) {
    if (all->overflow)
        return false;
    double *cuts = resize(NULL, (size_t)(2 + 2 * all->n) * sizeof(double));
    for (int i = 0; i < all->n; i++) {
        Border e = all->edge[i];
        V axis = edge_dir(e);
        double len = dist(e.a, e.b);
        cuts[0] = 0;
        cuts[1] = len;
        int n = 2;
        for (int j = 0; j < all->n; j++) {
            if (i == j)
                continue;
            Border t = all->edge[j];
            V u = sub(t.b, t.a), delta = sub(t.a, e.a);
            double det = cross(axis, u);
            if (fabs(det) < 1e-8) {
                if (fabs(cross(delta, axis)) > .01)
                    continue;
                cuts[n++] = clamp(dot(delta, axis), 0, len);
                cuts[n++] = clamp(dot(sub(t.b, e.a), axis), 0, len);
            } else {
                double x = cross(delta, u) / det, y = cross(delta, axis) / det;
                if (y >= -.00001 && y <= 1.00001 && x > 0 && x < len)
                    cuts[n++] = x;
            }
        }
        qsort(cuts, (size_t)n, sizeof(double), sort_number);
        for (int j = 1; j < n; j++) {
            if (cuts[j] - cuts[j - 1] < .005)
                continue;
            V a = add(e.a, mul(axis, cuts[j - 1])), b = add(e.a, mul(axis, cuts[j]));
            V mid = center_of(a, b), shift = mul(perp(axis), .01);
            bool left = region_inside(all, add(mid, shift)), right = region_inside(all, sub(mid, shift));
            if (left == right)
                continue;
            Border item = e;
            item.a = left ? a : b;
            item.b = left ? b : a;
            bool duplicate = false;
            for (int k = 0; k < result->n; k++) {
                Border *prev = result->edge + k;
                if (dist(prev->a, item.a) < .01 && dist(prev->b, item.b) < .01) {
                    duplicate = true;
                    if (item.upper)
                        *prev = item;
                    break;
                }
            }
            if (!duplicate)
                add_edge(result, item);
            if (result->overflow) {
                free(cuts);
                return false;
            }
        }
    }
    free(cuts);
    return true;
}
static RoofEdge build_edge(Border edge, Json *level, Json *s, bool plain);
static int clean_loop(Border *loop, int n, Json *s) {
    double alcove = number(s, "roofMinAlcove", 24);
    for (int i = 0; i < n && n > 3;) {
        int j = (i + 1) % n;
        Border a = loop[i], b = loop[j];
        if (dot(edge_dir(a), edge_dir(b)) > .999999 && a.upper == b.upper && a.gable == b.gable) {
            Border joined = dist(a.a, a.b) >= dist(b.a, b.b) ? a : b;
            joined.a = a.a;
            joined.b = b.b;
            loop[i] = joined;
            memmove(loop + j, loop + j + 1, (size_t)(n - j - 1) * sizeof(Border));
            n--;
            i = 0;
        } else
            i++;
    }
    // Close shallow inward notches so short returns do not make extra valleys.
    if (s && n >= 8)
        for (int i = 0; i < n; i++) {
            Border a = loop[i], b = loop[(i + 1) % n], c = loop[(i + 2) % n], d = loop[(i + 3) % n],
                   e = loop[(i + 4) % n];
            if (a.upper || b.upper || c.upper || d.upper || e.upper || b.line || c.line || d.line ||
                cross(edge_dir(a), edge_dir(b)) < .99 || dot(edge_dir(a), edge_dir(c)) < .99999 ||
                dot(edge_dir(b), edge_dir(d)) > -.99999 || dot(edge_dir(a), edge_dir(e)) < .99999 ||
                fabs(cross(edge_dir(a), sub(e.a, a.a))) > .5)
                continue;
            double width = dist(c.a, c.b);
            bool small = width < alcove && fmax(dist(b.a, b.b), dist(d.a, d.b)) < alcove;
            if (!small &&
                width >= build_edge(b, NULL, s, false).overhang + build_edge(d, NULL, s, false).overhang + 1)
                continue;
            Border *tmp = resize(NULL, (size_t)n * sizeof(Border));
            tmp[0] = dist(a.a, a.b) >= dist(e.a, e.b) ? a : e;
            tmp[0].a = a.a;
            tmp[0].b = e.b;
            for (int j = 1; j < n - 4; j++)
                tmp[j] = loop[(i + 4 + j) % n];
            n -= 4;
            memcpy(loop, tmp, sizeof(Border) * (size_t)n);
            free(tmp);
            i = -1;
            if (n < 8)
                break;
        }
    return n;
}
static double rise_allowance(Json *s) {
    return num(s, "roofRaiseLower") +
           (is(s, "roofFraming", "trusses") ? num(s, "roofHeelHeight") : num(s, "roofRaiseOffPlate"));
}
static double square_depth(Json *s, double pitch) {
    return clamp(number(s, "roofThickness", 8.75), .01, 1200) * hypot(1, pitch / 12);
}
static const char *roof_cover(Json *s, double pitch) {
    const char *key = pitch < 2 ? "roofLowSlopeMaterial" : "roofMaterial", *cover = text(s, key);
    return *cover ? cover : pitch < 2 ? "roof-membrane-white" : "roof-shingle-charcoal";
}
static void set_style(Border *loop, int n, const char *style, Json *s, Boundary *source) {
    if (!style || SAME(style, "keep"))
        return;
    int high = 0;
    double max = 0;
    Bounds b = {0};
    for (int i = 0; i < n; i++) {
        Border e = loop[i];
        include(&b, e.a);
        if (e.upper || !e.wall)
            continue;
        double v0 = dist(e.a, e.b) * (edge_dir(e).x > .7 ? 2 : 1);
        if (v0 > max) {
            max = v0;
            high = i;
        }
    }
    double half = fmin(b.hi.x - b.lo.x, b.hi.y - b.lo.y) * .5, pitch = number(s, "roofPitch", 6);
    for (int i = 0; i < n; i++) {
        Border a = loop[(i + n - 1) % n], e = loop[i], next = loop[(i + 1) % n];
        Json *wall = e.wall;
        if (!wall || e.upper)
            continue;
        V d = edge_dir(e), before = edge_dir(a), after = edge_dir(next);
        double length0 = dist(e.a, e.b), other = fmax(dist(a.a, a.b), dist(next.a, next.b));
        bool end = cross(before, d) > .5 && cross(d, after) > .5 && dot(before, after) < -.95 &&
                   (length0 < other - .5 || (fabs(length0 - other) <= .5 && fabs(d.y) > fabs(d.x)));
        Json *r = node(OBJECT);
        double h = (e.bearing > 0 ? e.bearing : num(wall, "height")) + square_depth(s, pitch);
        if (SAME(style, "flat"))
            setnum(r, "pitch", 0);
        else if (SAME(style, "shed")) {
            V highdir = edge_dir(loop[high]);
            if (fabs(cross(d, highdir)) >= .1)
                setbool(r, "gable", true);
            else if (dot(d, highdir) > .9)
                setbool(r, "shedHigh", true);
            else
                setnum(r, "pitch", pitch);
        } else if (SAME(style, "dutch") && end) {
            setbool(r, "dutch", true);
            setnum(r, "upperStart", round(h + fmin(half * .4, 72) * pitch / 12));
        } else if (end && (SAME(style, "gable") || SAME(style, "saltbox") || SAME(style, "gambrel")))
            setbool(r, "gable", true);
        else if (SAME(style, "gambrel") || SAME(style, "mansard")) {
            bool mansard = SAME(style, "mansard");
            double lower = mansard ? 24 : clamp(pitch * 3, 16, 24);
            setnum(r, "pitch", lower);
            setnum(r, "upperPitch", mansard ? fmin(4, pitch) : pitch);
            setnum(r, "upperStart",
                   round(h + (mansard ? clamp(half * .2, 18, 48) : fmax(24, half * .3)) * lower / 12));
        } else if (SAME(style, "saltbox"))
            setnum(r, "pitch", d.x < -.5 ? fmin(24, pitch * 2) : pitch);
        /* All the walls carrying one eave must keep the same directive
           when a later edit splits it into separate roof edges. */
        for (int j = 0; j < source->n; j++) {
            Border part = source->edge[j];
            if (!part.wall || part.upper || fabs(cross(edge_dir(part), d)) > .002 ||
                fabs(cross(d, sub(part.a, e.a))) > .5)
                continue;
            double a0 = dot(d, sub(part.a, e.a)), b0 = dot(d, sub(part.b, e.a));
            if (fmin(length0, fmax(a0, b0)) - fmax(0, fmin(a0, b0)) < .01)
                continue;
            bool knee = flag(get(part.wall, "roof"), "knee");
            if (count(r) || knee) {
                Json *item = put(part.wall, "roof", copy(r));
                if (knee)
                    setbool(item, "knee", true);
            } else
                unset(part.wall, "roof");
        }
        drop(r);
    }
}

static RoofEdge build_edge(Border edge, Json *level, Json *s, bool plain) {
    Json *w = edge.wall, *r = plain ? NULL : edge.line ? edge.line : get(w, "roof");
    double pitch = clamp(number(s, "roofPitch", 6), 0, 120);
    // A low railing defines the perimeter. Porch posts carry the roof to the plate.
    bool rail = is(w, "kind", "deck-railing") || is(w, "kind", "railing");
    double h = rail ? num(level, "height") : number(w, "height", num(level, "height"));
    if (!rail && edge.bearing > 0)
        h = edge.bearing;
    if (edge.upper)
        h = num(level, "height");
    bool gable = !plain && (flag(r, "gable") || edge.gable);
    RoofEdge result = {.a = edge.a,
                       .b = edge.b,
                       .wall = w ? w : edge.line,
                       .base = num(level, "elevation") + h + square_depth(s, pitch) + rise_allowance(s),
                       .pitch = clamp(number(r, "pitch", pitch), 0, 120),
                       .fixed = edge.upper || gable || flag(r, "shedHigh"),
                       .abut = edge.upper};
    double eave = number(s, "eaveOverhang", 18);
    if (result.fixed) {
        result.overhang = edge.upper ? 0 : number(r, "overhang", gable ? number(s, "gableOverhang", 12) : eave);
    } else if (!flag(s, "roofSameEaves") && option(s, "roofSameHeight", true)) {
        double factor = result.pitch > .01 && pitch > .01 ? clamp(pitch / result.pitch, .25, 2) : 1;
        result.overhang = edge.line ? eave * factor : number(r, "overhang", eave * factor);
    } else {
        result.overhang = edge.line ? eave : number(r, "overhang", eave);
        result.base += (result.pitch * result.overhang - pitch * eave) / 12;
    }
    if (!plain && edge.line && edge.gable)
        result.overhang =
            number(edge.line, "overhang", fmax(number(s, "gableOverhang", 12), eave - edge.line_depth));
    if (!edge.upper && (flag(r, "dutch") || num(r, "upperPitch") > 0)) {
        result.change = num(level, "elevation") + number(r, "upperStart", h + 36);
        result.upper = flag(r, "dutch") ? 0 : clamp(num(r, "upperPitch"), 0, 120);
    }
    return result;
}
typedef struct {
    Json *level, *s, *out;
    RoofEdge *edges;
    int n;
} Draft;
static void plane_id(Json *out, Json *plane, Json *level, RoofEdge e, int stage) {
    char key[512], name[560];
    if (e.wall && *id(e.wall))
        format_utf8(key, sizeof key, "rf_%.460s%s", id(e.wall), stage ? "_u1" : "");
    else
        format_utf8(key, sizeof key, "rf_%.400s_%.0f_%.0f%s", id(level), (e.a.x + e.b.x) * .5,
                    (e.a.y + e.b.y) * .5, stage ? "_u1" : "");
    snprintf(name, sizeof name, "%s", key);
    for (int k = 2; find_id(out, name); k++)
        snprintf(name, sizeof name, "%s_%d", key, k);
    setstr(plane, "id", name);
}
static Json *roof_data(Json *s, const char *level, V a, V b, V normal, double base, double pitch,
                       Json *outline) {
    Json *o = node(OBJECT);
    setstr(o, "levelId", level);
    setpt(o, "baseA", rounded_point(a));
    setpt(o, "baseB", rounded_point(b));
    setpt(o, "up", normal);
    setnum(o, "baseHeight", round(base * 1e4) / 1e4);
    setnum(o, "pitch", round(pitch * 1e6) / 1e6);
    setnum(o, "thickness", round(square_depth(s, pitch) * 1e4) / 1e4);
    setnum(o, "rafterDepth", number(s, "rafterDepth", 7.25));
    setstr(o, "framing", is(s, "roofFraming", "trusses") ? "trusses" : "rafters");
    setstr(o, "material", roof_cover(s, pitch));
    put(o, "outline", outline);
    return o;
}
static bool on_line(V a, V b, V normal, double c) {
    return fabs(dot(a, normal) - c) < .01 && fabs(dot(b, normal) - c) < .01;
}
static int simplify(V *q, int n) {
    for (int i = 0; i < n && n >= 3;) {
        V a = q[(i + n - 1) % n], b = q[i], c = q[(i + 1) % n];
        if (dist(a, b) < .0001 || dist(closest(b, a, c), b) < .0001) {
            memmove(q + i, q + i + 1, (size_t)(n - i - 1) * sizeof(V));
            n--;
            i = 0;
        } else
            i++;
    }
    return n;
}
static Json *edge_offset(V *q, int n, double *shift) {
    Json *poly = node(ARRAY);
    for (int i = 0; i < n; i++) {
        int j = (i + n - 1) % n;
        V a = unit(sub(q[i], q[j])), b = unit(sub(q[(i + 1) % n], q[i]));
        V first = add(q[i], mul(perp(a), shift[j])), second = add(q[i], mul(perp(b), shift[i])), result;
        if (!line_cross(first, a, second, b, &result) || dist(result, q[i]) > 1e5)
            result = second;
        // A shallow gable can meet the eave exactly after both overhangs
        // are applied. That corner belongs to both edges, once.
        result = rounded_point(result);
        if (!count(poly) || dist(xy(at(poly, count(poly) - 1)), result) >= .01)
            push(poly, point(result));
    }
    if (count(poly) > 1 && dist(xy(at(poly, 0)), xy(at(poly, count(poly) - 1))) < .01)
        remove_at(poly, count(poly) - 1);
    return poly;
}
static bool make_face(void *context, RoofFace face, V *q, int n) {
    Draft *draft = context;
    if (n > 2048 || count(draft->out) >= 4096)
        return false;
    n = simplify(q, n);
    if (n < 3 || fabs(ring_area(q, n)) < 1)
        return true;
    RoofEdge e = draft->edges[face.edge];
    double *shift = calloc((size_t)n, sizeof(double));
    if (!shift)
        return false;
    for (int i = 0; i < n; i++) {
        V a = q[i], b = q[(i + 1) % n];
        if (!face.stage && on_line(a, b, face.normal, face.offset)) {
            shift[i] =
                (dot(e.a, face.normal) - e.overhang - face.offset) * dot(face.normal, perp(unit(sub(b, a))));
            continue;
        }
        for (int j = 0; j < draft->n; j++) {
            RoofEdge t = draft->edges[j];
            if (!t.fixed || t.overhang <= 0)
                continue;
            V dir = unit(sub(t.b, t.a)), normal = perp(dir);
            double d = dot(sub(center_of(a, b), t.a), dir);
            if (d < -1 || d > dist(t.a, t.b) + 1 || !on_line(a, b, normal, dot(t.a, normal)))
                continue;
            shift[i] = -t.overhang * dot(dir, unit(sub(b, a)));
            break;
        }
    }
    Json *ring = edge_offset(q, n, shift);
    free(shift);
    if (!normalize_outline(ring)) {
        drop(ring);
        return false;
    }
    V a = e.a, b = e.b;
    double base = e.base;
    if (face.stage) {
        a = add(a, mul(face.normal, face.offset - dot(a, face.normal)));
        b = add(b, mul(face.normal, face.offset - dot(b, face.normal)));
        base = face.start;
    }
    Json *o = roof_data(draft->s, id(draft->level), a, b, face.normal, base, face.pitch, ring);
    plane_id(draft->out, o, draft->level, e, face.stage);
    setbool(o, "auto", true);
    push(draft->out, o);
    return true;
}
typedef struct {
    int start, n, parent;
    double area;
} RegionRing;
static bool flat_region(Draft *draft) {
    RoofEdge e = draft->edges[0];
    V *q = resize(NULL, (size_t)draft->n * sizeof(V));
    double *shift = resize(NULL, (size_t)draft->n * sizeof(double));
    Json *holes = node(ARRAY), *outline = NULL;
    for (int i = 0; i < draft->n;) {
        int n = 0, start = i;
        do {
            RoofEdge edge = draft->edges[i++];
            q[n] = edge.a;
            shift[n++] = -edge.overhang;
            if (edge.next == start)
                break;
        } while (i < draft->n);
        Json *ring = edge_offset(q, n, shift);
        if (!normalize_outline(ring)) {
            drop(ring);
            drop(holes);
            drop(outline);
            free(q);
            free(shift);
            return false;
        }
        if (start == 0)
            outline = ring;
        else
            push(holes, ring);
    }
    free(q);
    free(shift);
    V normal = perp(unit(sub(e.b, e.a)));
    Json *o = roof_data(draft->s, id(draft->level), e.a, e.b, normal,
                        e.base - square_depth(draft->s, number(draft->s, "roofPitch", 6)) +
                            number(draft->s, "roofThickness", 8.75),
                        0, outline);
    if (count(holes))
        put(o, "cutouts", holes);
    else
        drop(holes);
    plane_id(draft->out, o, draft->level, e, 0);
    setbool(o, "auto", true);
    push(draft->out, o);
    return true;
}

static void make_returns(Draft *d, int n) {
    for (int i = 0; i < n; i++) {
        RoofEdge g = d->edges[i];
        Json *ret = get(get(g.wall, "roof"), "roofReturn");
        if (!g.fixed || !ret || is(ret, "style", "none") || !flag(get(g.wall, "roof"), "gable"))
            continue;
        V tangent = unit(sub(g.b, g.a)), out = mul(perp(tangent), -1);
        double length0 = dist(g.a, g.b), depth = fmax(1, g.overhang + fmax(0, num(ret, "extend")));
        bool full = is(ret, "style", "full");
        for (int j = 0; j < (full ? 1 : 2); j++) {
            RoofEdge close = d->edges[(i + (j ? 1 : n - 1)) % n], next = d->edges[(i + 1) % n];
            if (close.fixed || close.pitch < .5 || (full && next.fixed))
                continue;
            V corner = j ? g.b : g.a, dir = j ? mul(tangent, -1) : tangent;
            double extent = full ? length0 + next.overhang : clamp(number(ret, "length", 24), 6, length0 * .5);
            double h = close.base - close.pitch / 12 * close.overhang,
                   pitch = option(ret, "sloping", true) ? close.pitch : 0;
            bool hip = (!get(ret, "style") || is(ret, "style", "hip")) && pitch > 0 &&
                       extent - depth > -close.overhang;
            V a = sub(corner, mul(dir, close.overhang)), b = add(corner, mul(dir, extent)),
              c = add(a, mul(out, depth)), e = add(b, mul(out, depth)), x = sub(b, mul(dir, hip ? depth : 0));
            for (int k = 0; k < (hip ? 2 : 1); k++) {
                V corners[] = {k ? e : a, k ? b : c, k ? x : e, x};
                Json *ring = node(ARRAY);
                for (int t = 0; t < (k ? 3 : 4); t++)
                    push(ring, point(rounded_point(corners[t])));
                if (!normalize_outline(ring) || count(d->out) >= 4096) {
                    drop(ring);
                    continue;
                }
                Json *o =
                    roof_data(d->s, id(d->level), k ? e : c, k ? b : e, mul(k ? dir : out, -1), h, pitch, ring);
                if (!pitch)
                    setnum(o, "thickness", number(d->s, "fasciaHeight", 7.25) + 1.5);
                setstr(o, "returnOf", id(g.wall));
                setbool(o, "auto", true);
                char uid[512];
                format_utf8(uid, sizeof uid, "rf_%.450s_ret%s%s", id(g.wall),
                            full ? ""
                            : j  ? "b"
                                 : "a",
                            k ? "_h" : "");
                if (find_id(d->out, uid)) {
                    drop(o);
                    continue;
                }
                setstr(o, "id", uid);
                Json *options = put(o, "options", node(OBJECT));
                setbool(options, "gutters", flag(ret, "gutters"));
                if (get(ret, "shadowBoards"))
                    setbool(options, "shadowBoards", flag(ret, "shadowBoards"));
                if (get(ret, "ridgeCaps"))
                    setbool(options, "ridgeCaps", flag(ret, "ridgeCaps"));
                push(d->out, o);
            }
        }
    }
}
typedef struct {
    Border *run;
    int n;
    bool keep;
} Extension;
static const char *bay_mode(Border e) {
    return text(get(e.wall, "roof"), "bayRoof");
}
static int collapse_bays(Border *ring, int n, Extension *out, int *nr) {
    for (int guard = 0; guard < 24 && n >= 6; guard++) {
        bool found = false;
        for (int i = 0; i < n; i++) {
            const char *mode = bay_mode(ring[i]);
            int cnt = 0;
            Border before = ring[(i + n - 1) % n];
            if (*mode && !*bay_mode(before)) {
                while (cnt < n - 2 && *bay_mode(ring[(i + cnt) % n]))
                    cnt++;
            } else if (flag(get(ring[(i + 1) % n].wall, "roof"), "extendDown") &&
                       cross(edge_dir(before), edge_dir(ring[i])) < -.99 &&
                       dot(edge_dir(before), edge_dir(ring[(i + 1) % n])) > .99)
                cnt = 3;
            if (cnt < 2 || n - cnt < 3)
                continue;
            Border after = ring[(i + cnt) % n];
            V dir = edge_dir(before), outward = mul(perp(dir), -1);
            if (before.upper || after.upper || dot(dir, edge_dir(after)) < .999 ||
                fabs(dot(sub(after.a, before.b), outward)) > .5 || dot(sub(after.a, before.b), dir) < 1)
                continue;
            double depth = 0, length0 = 0;
            Border front = ring[i];
            bool outside = true;
            for (int j = 0; j < cnt; j++) {
                Border e = ring[(i + j) % n];
                double h = dot(sub(e.b, before.b), outward);
                if ((j < cnt - 1 && h < .5) || e.upper) {
                    outside = false;
                    break;
                }
                if (dist(e.a, e.b) > length0) {
                    front = e;
                    length0 = dist(e.a, e.b);
                }
                depth = fmax(depth, h);
            }
            if (!outside)
                continue;
            Border *temp = resize(NULL, (size_t)(n + 1) * sizeof(Border));
            int m = 0;
            if (SAME(mode, "rect")) {
                if (cnt < 3) {
                    free(temp);
                    continue;
                }
                V q[] = {before.b, add(before.b, mul(outward, depth)), add(after.a, mul(outward, depth)),
                         after.a};
                for (int j = 0; j < 3; j++) {
                    temp[m] = front;
                    temp[m].a = q[j];
                    temp[m++].b = q[j + 1];
                }
            } else {
                if (*nr >= 24) {
                    free(temp);
                    return n;
                }
                Extension *x = out + (*nr)++;
                *x = (Extension){resize(NULL, (size_t)cnt * sizeof(Border)), cnt, SAME(mode, "existing")};
                for (int j = 0; j < cnt; j++)
                    x->run[j] = ring[(i + j) % n];
                temp[m] = before;
                temp[m].a = before.b;
                temp[m++].b = after.a;
            }
            for (int j = cnt; j < n; j++)
                temp[m++] = ring[(i + j) % n];
            memcpy(ring, temp, sizeof(Border) * (size_t)m);
            free(temp);
            n = clean_loop(ring, m, NULL);
            found = true;
            break;
        }
        if (!found)
            break;
    }
    return n;
}
static bool extend_plane(Draft *d, Extension x, int start) {
    V a = x.run[0].a, b = x.run[x.n - 1].b, dir = unit(sub(b, a)), u = perp(dir);
    V probe = add(center_of(a, b), u);
    Json *target = NULL;
    for (int i = start; i < count(d->out); i++) {
        Json *r = at(d->out, i);
        if (dot(pt(r, "up"), u) > .999 && in_outline(get(r, "outline"), probe)) {
            target = r;
            break;
        }
    }
    if (!target)
        return false;
    Json *clip = ensure(target, "clipWalls", ARRAY);
    for (int i = 0; i < x.n; i++) {
        const char *name = id(x.run[i].wall);
        bool seen = false;
        EACH (clip, j)
            if (SAME(str(at(clip, j)), name))
                seen = true;
        if (!seen && *name)
            push(clip, string_value(name));
    }
    if (x.keep)
        return true;
    Json *ring = get(target, "outline");
    V mid = center_of(a, b);
    double best = 1e30;
    int edge = -1;
    EACH (ring, j) {
        V p = xy(at(ring, j)), q = xy(at(ring, (j + 1) % count(ring)));
        if (dot(unit(sub(q, p)), dir) < .9999)
            continue;
        double dx = dist(closest(mid, p, q), mid);
        if (dx < best) {
            best = dx;
            edge = j;
        }
    }
    if (edge < 0)
        return false;
    V first = xy(at(ring, edge)), last = xy(at(ring, (edge + 1) % count(ring))), prev = first, direction = dir;
    Json *result = node(ARRAY);
    for (int i = 0; i <= edge; i++)
        push(result, copy(at(ring, i)));
    for (int j = 0; j <= x.n; j++) {
        V line = first, next = dir, corner;
        if (j < x.n) {
            Border e = x.run[j];
            next = edge_dir(e);
            line = sub(e.a, mul(perp(next), build_edge(e, d->level, d->s, false).overhang));
        }
        if (!line_cross(prev, direction, line, next, &corner) || dist(corner, a) > 1e6 ||
            (j == 0 && dot(sub(corner, first), dir) < -.01) ||
            (j == x.n && dot(sub(corner, last), dir) > .01)) {
            drop(result);
            return false;
        }
        push(result, point(rounded_point(corner)));
        prev = line;
        direction = next;
    }
    for (int i = edge + 1; i < count(ring); i++)
        push(result, copy(at(ring, i)));
    if (!normalize_outline(result)) {
        drop(result);
        return false;
    }
    put(target, "outline", result);
    return true;
}

/* A wing can split a continuous roof surface into several sweep faces.
   Cancel common edges only within the same slope and height. Keep the
   original pieces when their boundary has a hole or a second loop. */
typedef struct {
    V a, b, lo, hi;
    int owner, group;
    bool reverse, internal;
} Seam;
static int roof_point_order(V a, V b) {
    return a.x != b.x ? (a.x > b.x) - (a.x < b.x) : (a.y > b.y) - (a.y < b.y);
}
static int by_seam(const void *p, const void *q) {
    const Seam *a = p, *b = q;
    int c = roof_point_order(a->lo, b->lo);
    return c ? c : roof_point_order(a->hi, b->hi);
}
static int by_group(const void *p, const void *q) {
    const Seam *a = p, *b = q;
    return a->group - b->group;
}
static int primary_plane(int *groups, int i) {
    while (i != groups[i]) {
        groups[i] = groups[groups[i]];
        i = groups[i];
    }
    return i;
}
static bool same_surface(Json *a, Json *b) {
    if (fabs(num(a, "pitch") - num(b, "pitch")) > 1e-6)
        return false;
    if (num(a, "pitch") < 1e-6)
        return fabs(num(a, "baseHeight") - num(b, "baseHeight")) < .001;
    return dot(pt(a, "up"), pt(b, "up")) > 1 - 1e-9 &&
           fabs(roof_z(a, pt(b, "baseA")) - num(b, "baseHeight")) < .001;
}
static V seam_point(V p) {
    return v(floor(p.x * 100 + .5), floor(p.y * 100 + .5));
}
static void merge_slopes(Json *out, int start) {
    int end = count(out), n = end - start, total = 0;
    if (n < 2)
        return;
    for (int i = start; i < end; i++)
        total += count(get(at(out, i), "outline"));
    if (total <= 0 || total > 65536)
        return;
    int *groups = resize(NULL, (size_t)n * sizeof(int));
    Seam *edges = resize(NULL, (size_t)total * sizeof *edges);
    int used = 0;
    for (int i = 0; i < n; i++) {
        groups[i] = i;
        Json *ring = get(at(out, start + i), "outline");
        EACH (ring, j) {
            V a = xy(at(ring, j)), b = xy(at(ring, (j + 1) % count(ring))), x = seam_point(a),
              y = seam_point(b);
            bool reverse = roof_point_order(x, y) > 0;
            edges[used++] = (Seam){a, b, reverse ? y : x, reverse ? x : y, i, i, reverse, false};
        }
    }
    qsort(edges, (size_t)total, sizeof *edges, by_seam);
    int joins = 0;
    for (int i = 0; i < total;) {
        int j = i + 1;
        while (j < total && !by_seam(edges + i, edges + j))
            j++;
        if (j - i == 2 && edges[i].reverse != edges[i + 1].reverse) {
            int a = edges[i].owner, b = edges[i + 1].owner;
            if (a != b && same_surface(at(out, start + a), at(out, start + b))) {
                int x = primary_plane(groups, a), y = primary_plane(groups, b);
                if (x != y) {
                    if (strcmp(id(at(out, start + x)), id(at(out, start + y))) < 0)
                        groups[y] = x;
                    else
                        groups[x] = y;
                    joins++;
                }
                edges[i].internal = edges[i + 1].internal = true;
            }
        }
        i = j;
    }
    if (joins) {
        for (int i = 0; i < total; i++)
            edges[i].group = primary_plane(groups, edges[i].owner);
        qsort(edges, (size_t)total, sizeof *edges, by_group);
        Boundary *loops = resize(NULL, sizeof(Boundary));
        Border *chain = resize(NULL, ROOF_EDGES * sizeof *chain);
        V *points = resize(NULL, ROOF_EDGES * sizeof(V));
        for (int i = 0; i < total;) {
            int group = edges[i].group, j = i;
            loops->n = 0;
            loops->overflow = false;
            bool joined = false;
            while (j < total && edges[j].group == group) {
                Seam edge = edges[j++];
                if (edge.internal)
                    joined = true;
                else
                    add_edge(loops, (Border){.a = edge.a, .b = edge.b});
            }
            if (joined && !loops->overflow && loops->n >= 3 && loops->n <= ROOF_EDGES &&
                next_loop(loops, 0, chain) == loops->n) {
                for (int k = 0; k < loops->n; k++)
                    points[k] = chain[k].a;
                int size = simplify(points, loops->n);
                if (size >= 3 && ring_area(points, size) > 0) {
                    Json *ring = node(ARRAY);
                    for (int k = 0; k < size; k++)
                        push(ring, point(points[k]));
                    if (normalize_outline(ring)) {
                        put(at(out, start + group), "outline", ring);
                        for (int k = i; k < j; k++)
                            if (edges[k].owner != group)
                                groups[edges[k].owner] = -1;
                    } else
                        drop(ring);
                }
            }
            i = j;
        }
        for (int i = n - 1; i >= 0; i--)
            if (groups[i] < 0)
                remove_at(out, start + i);
        free(points);
        free(chain);
        free(loops);
    }
    free(edges);
    free(groups);
}

static bool generate_region(Draft *d, Border *ordered, RegionRing *rings, int nr, int k, bool plain) {
    d->n = 0;
    int moving = 0;
    bool flat = true;
    for (int j = 0; j < nr; j++) {
        if (j != k && rings[j].parent != k)
            continue;
        int start = d->n;
        if (start + rings[j].n > ROOF_EDGES)
            return false;
        for (int t = 0; t < rings[j].n; t++) {
            RoofEdge edge = build_edge(ordered[rings[j].start + t], d->level, d->s, plain);
            edge.next = t + 1 == rings[j].n ? start : d->n + 1;
            d->edges[d->n++] = edge;
            if (!edge.fixed) {
                moving++;
                if (edge.pitch > .01 || edge.change > 0)
                    flat = false;
            }
        }
    }
    if (!moving)
        return true;
    int first = count(d->out);
    bool ok = flat ? flat_region(d) : roof_skeleton(d->edges, d->n, make_face, d);
    if (ok && !flat)
        merge_slopes(d->out, first);
    if (ok && !flat && !plain)
        make_returns(d, rings[k].n);
    return ok;
}
static bool build_level_roofs(Json *p, Json *l, Json *above, Json *out, const char *style, bool *fallback) {
    Boundary *all = calloc(2, sizeof(Boundary));
    if (!all)
        return false;
    Boundary *result = all + 1;
    bool ok = footprint_borders(p, l, false, all);
    if (ok)
        gable_bumps(p, l, all);
    if (!ok || !footprint_borders(p, above, true, all) || !difference(all, result)) {
        free(all);
        return false;
    }
    Json *s = settings(p);
    RegionRing *rings = resize(NULL, sizeof(RegionRing) * ROOF_EDGES);
    Border *ordered = resize(NULL, sizeof(Border) * ROOF_EDGES * 2),
           *buf = resize(NULL, sizeof(Border) * ROOF_EDGES);
    V *q = resize(NULL, sizeof(V) * ROOF_EDGES);
    int nr = 0, total = 0;
    for (int i = 0; i < result->n; i++) {
        if (result->edge[i].used)
            continue;
        int n = next_loop(result, i, buf);
        if (n < 3 || nr >= ROOF_EDGES) {
            ok = false;
            break;
        }
        n = clean_loop(buf, n, s);
        for (int j = 0; j < n; j++)
            q[j] = buf[j].a;
        double area = ring_area(q, n);
        if (fabs(area) < 1)
            continue;
        if (area > 0)
            set_style(buf, n, style, s, all);
        rings[nr++] = (RegionRing){total, n, -1, area};
        memcpy(ordered + total, buf, (size_t)n * sizeof(Border));
        total += n;
    }
    for (int i = 0; i < nr; i++) {
        if (rings[i].area >= 0)
            continue;
        double best = 1e30;
        for (int j = 0; j < nr; j++) {
            RegionRing o = rings[j];
            if (o.area <= 0 || o.area >= best)
                continue;
            for (int k = 0; k < o.n; k++)
                q[k] = ordered[o.start + k].a;
            if (inside(ordered[rings[i].start].a, q, o.n)) {
                rings[i].parent = j;
                best = o.area;
            }
        }
    }
    Draft d = {l, s, out, resize(NULL, sizeof(RoofEdge) * ROOF_EDGES), 0};
    for (int i = 0; i < nr && ok; i++) {
        if (rings[i].area <= 0)
            continue;
        int before = count(out);
        Extension ext[24];
        int ne = 0;
        int start = rings[i].start, n = rings[i].n;
        memcpy(buf, ordered + start, (size_t)n * sizeof(Border));
        rings[i].n = collapse_bays(ordered + start, n, ext, &ne);
        ok = generate_region(&d, ordered, rings, nr, i, false);
        for (int t = 0; t < ne; t++) {
            if (ok)
                ok = extend_plane(&d, ext[t], before);
            free(ext[t].run);
        }
        rings[i].n = n;
        memcpy(ordered + start, buf, (size_t)n * sizeof(Border));
        if (!ok) {
            while (count(out) > before)
                remove_at(out, count(out) - 1);
            if (fallback)
                *fallback = true;
            ok = generate_region(&d, ordered, rings, nr, i, true);
        }
    }
    free(d.edges);
    free(q);
    free(ordered);
    free(rings);
    free(buf);
    free(all);
    return ok;
}
Json *roof_at(Json *p, const char *level, V at0, const char *preferred) {
    Json *planes = get(p, "roofPlanes"), *result = NULL;
    double height = -1e30;
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (!is(o, "levelId", level) || get(o, "dormerId") || get(o, "returnOf") ||
            !in_outline(get(o, "outline"), at0))
            continue;
        if (preferred && SAME(id(o), preferred))
            return o;
        double h = roof_z(o, at0);
        if (h > height) {
            height = h;
            result = o;
        }
    }
    return result;
}
static bool same_plane(Json *a, Json *b) {
    if (!is(a, "levelId", text(b, "levelId")) || fabs(num(a, "pitch") - num(b, "pitch")) > 1e-6 ||
        fabs(num(a, "baseHeight") - num(b, "baseHeight")) > .01 || dist(pt(a, "up"), pt(b, "up")) > 1e-6)
        return false;
    Json *ring = get(a, "outline"), *other = get(b, "outline");
    int n = count(ring);
    if (n != count(other))
        return false;
    for (int i = 0; i < n; i++) {
        int j = 0;
        while (j < n && dist(xy(at(ring, j)), xy(at(other, (i + j) % n))) < .01)
            j++;
        if (j == n)
            return true;
    }
    return false;
}
static bool retained(Json *s, Json *r) {
    return !flag(r, "auto") &&
           (get(r, "dormerId") || option(s, flag(r, "edited") ? "roofRetainEdited" : "roofRetainManual", true));
}
static bool masked(Json *s, Json *r, Json *planes) {
    Json *ring = get(r, "outline");
    V center = {0};
    EACH (ring, i)
        center = add(center, xy(at(ring, i)));
    center = mul(center, 1.0 / fmax(1, count(ring)));
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (!retained(s, o) || !is(o, "levelId", text(r, "levelId")))
            continue;
        if (SAME(id(o), id(r)))
            return true;
        if (fabs(num(o, "pitch") - num(r, "pitch")) > 1e-6 || dist(pt(o, "up"), pt(r, "up")) > .0001 ||
            fabs(roof_z(o, center) - roof_z(r, center)) > .01)
            continue;
        if (in_outline(get(o, "outline"), center))
            return true;
    }
    return false;
}
bool rebuild_roofs(Json *p, const char *style, bool *fallback) {
    Json *planes = get(p, "roofPlanes"), *out = node(ARRAY), *s = settings(p), *levels = get(p, "levels");
    if (fallback)
        *fallback = false;
    int last = count(levels) - 1;
    if (flag(s, "roofIgnoreTopFloor")) {
        int top = -1;
        for (int i = last; i >= 0; i--) {
            Json *l = at(levels, i);
            if (!is(l, "kind", "floor"))
                continue;
            Faces f = detect(p, id(l));
            bool built = f.n > 0;
            free_faces(&f);
            if (built) {
                if (top >= 0) {
                    last = top - 1;
                    break;
                }
                top = i;
            }
        }
    }
    for (int i = 0; i <= last; i++) {
        Json *l = at(levels, i);
        if (is(l, "kind", "basement"))
            continue;
        if (!build_level_roofs(p, l, i == last ? NULL : at(levels, i + 1), out, style, fallback)) {
            drop(out);
            return false;
        }
    }
    for (int i = count(out) - 1; i >= 0; i--) {
        Json *o = at(out, i);
        if (masked(s, o, planes)) {
            remove_at(out, i);
            continue;
        }
        if (!find_id(planes, id(o)))
            EACH (planes, j) {
                Json *r = at(planes, j);
                if (flag(r, "auto") && !find_id(out, id(r)) && same_plane(o, r)) {
                    setstr(o, "id", id(r));
                    break;
                }
            }
    }
    for (int i = count(planes) - 1; i >= 0; i--) {
        Json *r = at(planes, i);
        if (retained(s, r))
            continue;
        Json *draft = find_id(out, id(r));
        if (!draft) {
            erase(p, r);
            continue;
        }
        const char *generated[] = {"clipWalls", "cutouts", "returnOf"};
        for (int j = 0; j < COUNT(generated); j++)
            if (!get(draft, generated[j]))
                unset(r, generated[j]);
        merge_fields(r, draft);
    }
    EACH (out, i)
        if (!find_id(planes, id(at(out, i))))
            push(planes, copy(at(out, i)));
    drop(out);
    return true;
}
void mark_plane(Json *p, Json *r) {
    if (flag(r, "auto")) {
        setbool(r, "auto", false);
        setbool(r, "edited", true);
        setbool(settings(p), "autoRoof", false);
    }
}
bool roof_update(Json *p) {
    if (flag(settings(p), "autoRoof") && !rebuild_roofs(p, NULL, NULL))
        return false;
    return refresh_children(p);
}

static void plane_runs(Json *o, double *lo, double *hi) {
    Json *ring = get(o, "outline");
    V u = pt(o, "up"), a = pt(o, "baseA");
    *lo = INFINITY;
    *hi = -INFINITY;
    EACH (ring, i) {
        double t = dot(sub(xy(at(ring, i)), a), u);
        *lo = fmin(*lo, t);
        *hi = fmax(*hi, t);
    }
    if (!count(ring))
        *lo = *hi = 0;
}
static double target_run(const char *key, double lo, double hi) {
    return SAME(key, "fascia") ? lo : SAME(key, "ridge") ? hi : 0;
}
bool change_plane(Json *o, const char *key, double value, const char *lock) {
    double lo, hi;
    plane_runs(o, &lo, &hi);
    if (!isfinite(value) || count(get(o, "outline")) < 3)
        return false;
    double pitch = num(o, "pitch"), base = num(o, "baseHeight");
    double pivot = target_run(lock, lo, hi), run = target_run(key, lo, hi);
    double fixed = base + pitch * pivot / 12, old = base + pitch * run / 12;
    if (SAME(key, "overhang")) {
        Json *ring = copy(get(o, "outline"));
        V u = pt(o, "up");
        EACH (ring, i) {
            V q = xy(at(ring, i));
            if (fabs(dot(sub(q, pt(o, "baseA")), u) - lo) < .05)
                setxy(at(ring, i), rounded_point(add(q, mul(u, -fmax(0, value) - lo))));
        }
        if (!normalize_outline(ring)) {
            drop(ring);
            return false;
        }
        put(o, "outline", ring);
        return true;
    }
    double next = pitch;
    if (SAME(key, "pitch"))
        next = value;
    else if (SAME(lock, "pitch") || SAME(key, lock) || fabs(run - pivot) < .5) {
        setnum(o, "baseHeight", base + value - old);
        return true;
    } else
        next = 12 * (value - fixed) / (run - pivot);
    if (next < 0 || next > 120 || !isfinite(next))
        return false;
    setnum(o, "thickness", num(o, "thickness") * hypot(1, next / 12) / hypot(1, pitch / 12));
    setnum(o, "pitch", next);
    setnum(o, "baseHeight", fixed - next * pivot / 12);
    return true;
}
static Json *joined_ring(Json *plane, V pos, V p, V d) {
    Json *ring = get(plane, "outline");
    int n = count(ring);
    if (n < 3 || n > 2048)
        return NULL;
    double best = INFINITY;
    int k = 0;
    V *q = resize(NULL, sizeof(V) * (size_t)n);
    EACH (ring, i)
        q[i] = xy(at(ring, i));
    for (int i = 0; i < n; i++) {
        double dx = dist(pos, closest(pos, q[i], q[(i + 1) % n]));
        if (dx < best) {
            k = i;
            best = dx;
        }
    }
    double before = ring_area(q, n);
    V a = q[(k + n - 1) % n], b = q[(k + 2) % n], x, y;
    Json *result = NULL;
    if (line_cross(a, sub(q[k], a), p, d, &x) && line_cross(b, sub(q[(k + 1) % n], b), p, d, &y) &&
        dist(x, y) >= 1) {
        q[k] = rounded_point(x);
        q[(k + 1) % n] = rounded_point(y);
        double area = ring_area(q, n);
        if (area * before > 0 && fabs(area) >= 8 && fabs(area) <= fabs(before) * 50) {
            result = node(ARRAY);
            for (int i = 0; i < n; i++)
                push(result, point(q[i]));
            if (!normalize_outline(result)) {
                drop(result);
                result = NULL;
            }
        }
    }
    free(q);
    return result;
}
static bool meet_planes(Json *a, Json *b, V first, const V *second) {
    if (!a || !b || a == b || !is(b, "levelId", text(a, "levelId")))
        return false;
    V n = sub(mul(pt(a, "up"), num(a, "pitch") / 12), mul(pt(b, "up"), num(b, "pitch") / 12));
    if (dot(n, n) < 1e-10)
        return false;
    V p = mul(n, (roof_z(b, v(0, 0)) - roof_z(a, v(0, 0))) / dot(n, n)), d = perp(unit(n));
    Json *left = joined_ring(a, first, p, d), *right = second ? joined_ring(b, *second, p, d) : NULL;
    if (!left || (second && !right)) {
        drop(left);
        drop(right);
        return false;
    }
    put(a, "outline", left);
    if (right)
        put(b, "outline", right);
    return true;
}
bool join_roofs(Json *a, Json *b, V first, V second) {
    return meet_planes(a, b, first, &second);
}
int sky_outline(Json *o, Json *r, V q[24]) {
    V u = r ? unit(pt(r, "up")) : v(0, 1);
    V center = pt(o, "center");
    double width = number(o, "width", 24),
           height =
               (is(o, "shape", "circle") ? width : number(o, "length", 24)) / hypot(1, num(r, "pitch") / 12);
    if (is(o, "shape", "circle") || is(o, "shape", "oval")) {
        for (int i = 0; i < 24; i++) {
            double a = 2 * PI * i / 24;
            q[i] = add(center, sub(mul(u, sin(a) * height * .5), mul(perp(u), cos(a) * width * .5)));
        }
        return 24;
    }
    footprint(center, atan2(-u.x, u.y), width, height, q);
    return 4;
}
typedef struct {
    V origin, axis, up;
    double hw;
    Json *settings, *dm, *host, *planes;
} DormerFrame;
static V dormer_point(DormerFrame *f, double x, double y) {
    return rounded_point(add(f->origin, add(mul(f->axis, x), mul(f->up, y))));
}
static void dormer_plane(DormerFrame *f, V *local, int n, double baseline, double h, double pitch, bool front) {
    for (int sign = 1; sign >= (front ? 1 : -1); sign -= 2) {
        Json *poly = node(ARRAY);
        for (int i = 0; i < n; i++)
            push(poly, point(dormer_point(f, local[i].x * sign, local[i].y)));
        if (!normalize_outline(poly)) {
            drop(poly);
            continue;
        }
        V a = front ? dormer_point(f, -f->hw, baseline) : dormer_point(f, baseline * sign, 0);
        V b = front ? dormer_point(f, f->hw, baseline) : dormer_point(f, baseline * sign, 12);
        V u = front ? f->up : mul(f->axis, sign);
        Json *r = roof_data(f->settings, text(f->dm, "levelId"), a, b, u, h, pitch, poly);
        setstr(r, "material", text(f->host, "material"));
        setstr(r, "dormerId", id(f->dm));
        char key[512];
        format_utf8(key, sizeof key, "%.450s_r%d", id(f->dm), count(f->planes) + 1);
        setstr(r, "id", key);
        push(f->planes, r);
    }
}
static int dormer_profile(V q[8], const char *kind, double hw, double eave, double pitch, double upper,
                          double inset) {
    double k = pitch / 12;
    int n = 0;
    if (eave > .0001)
        q[n++] = v(-hw - eave, -k * eave);
    if (SAME(kind, "barrel")) {
        double angle = atan(k), r = hw / sin(angle);
        q[n++] = v(-hw, 0);
        for (int i = 1; i <= 6; i++) {
            double phi = angle * (1 - i / 6.0);
            q[n++] = v(-r * sin(phi), r * (cos(phi) - cos(angle)));
        }
    } else {
        if (!n)
            q[n++] = v(-hw, 0);
        bool two = SAME(kind, "mansard") || SAME(kind, "gambrel");
        if (two)
            q[n++] = v(-hw + inset, k * inset);
        q[n++] = v(0, two ? k * inset + upper / 12 * (hw - inset) : k * hw);
    }
    return n;
}
static double ridge_distance(Json *host, V origin, V up) {
    Json *ring = get(host, "outline");
    double span = 1e30;
    EACH (ring, i) {
        V a = xy(at(ring, i)), b = xy(at(ring, (i + 1) % count(ring))), q;
        if (!line_cross(origin, up, a, sub(b, a), &q) || dist(closest(q, a, b), q) > .01)
            continue;
        double t = dot(sub(q, origin), up);
        if (t > 0)
            span = fmin(span, t);
    }
    return span;
}

Json *dormer_model(Json *p, Json *dm, Json *host) {
    double main_pitch = num(host, "pitch"), k = main_pitch / 12;
    if (!host || main_pitch < 2)
        return NULL;
    V u = pt(host, "up"), origin = pt(dm, "at"), q[8];
    double h = roof_z(host, origin), height = clamp(number(dm, "wallHeight", 48), 12, 1200);
    double hw = clamp(number(dm, "width", 66), 12, 2400) * .5, eave = clamp(number(dm, "overhang", 6), 0, 240);
    const char *kind = *text(dm, "type") ? text(dm, "type") : "gable";
    bool shed = SAME(kind, "shed"), mansard = SAME(kind, "mansard"), two = mansard || SAME(kind, "gambrel");
    double pitch = clamp(number(dm, "pitch", 8), .5, 120);
    double upper = two ? clamp(number(dm, "upperPitch", mansard ? 4 : 5), .5, 120) : pitch;
    double inset = clamp(number(dm, "inFromEave", mansard ? 14 : 18) - eave, 1, hw - 2);
    Json *s = settings(p);
    double span = ridge_distance(host, origin, u);
    if (shed) {
        double fit = 12 * (k - (height + square_depth(s, pitch)) / fmax(1, .9 * span));
        pitch = fmax(.5, fmin(fmin(pitch, fit), main_pitch - 1));
        if (k - pitch / 12 < .02)
            return NULL;
    } else {
        pitch = fmax(2, pitch);
        int n = dormer_profile(q, kind, hw, eave, pitch, upper, inset);
        double limit = k * span - 4 - square_depth(s, pitch);
        if (height + q[n - 1].y > limit)
            height = fmax(fmin(24, height), limit - q[n - 1].y);
        for (int i = 0; i < 60 && q[n - 1].y > limit - height && pitch > 2; i++) {
            pitch = fmax(2, pitch * .95 - .05);
            upper = two ? fmax(.5, upper * .95 - .05) : pitch;
            n = dormer_profile(q, kind, hw, eave, pitch, upper, inset);
        }
    }
    int n = dormer_profile(q, kind, hw, eave, pitch, upper, inset);
    double plate = h + height, base = plate + square_depth(s, pitch), slope = pitch / 12;
    double end = (base + q[n - 1].y - h) / k, edge = (base - slope * eave - h) / k;
    if (end <= hw + 1) {
        if (SAME(kind, "hip"))
            kind = "gable";
        if (mansard)
            kind = "gambrel";
    }
    Json *result = node(OBJECT), *planes = put(result, "planes", node(ARRAY)),
         *hole = put(result, "hole", node(ARRAY));
    DormerFrame frame = {origin, perp(u), u, hw, s, dm, host, planes};
    setnum(result, "wallHeight", height);
    setnum(result, "pitch", pitch);
    setnum(result, "upperPitch", upper);
    setnum(result, "base", h);
    setnum(result, "plate", plate);
    setstr(result, "type", kind);
    double cheek = height / (k - (shed ? slope : 0));
    setnum(result, "cheek", cheek);
    push(hole, point(dormer_point(&frame, -hw, 0)));
    push(hole, point(dormer_point(&frame, hw, 0)));
    bool hipped = SAME(kind, "hip") || SAME(kind, "mansard");
    if (shed) {
        double y = (base - h) / (k - slope);
        V poly[] = {{-hw - eave, -eave}, {hw + eave, -eave}, {hw + eave, y}, {-hw - eave, y}};
        dormer_plane(&frame, poly, 4, 0, base, pitch, true);
        push(hole, point(dormer_point(&frame, hw, y)));
        push(hole, point(dormer_point(&frame, -hw, y)));
    } else {
        if (hipped) {
            double x = mansard ? -hw + inset : 0, y = mansard ? inset : hw,
                   mid = mansard ? (base + slope * inset - h) / k : end;
            V sides[] = {{-hw - eave, -eave}, {x, y}, {x, mid}, {-hw - eave, edge}};
            V front[] = {{-hw - eave, -eave}, {hw + eave, -eave}, {-x, y}, {x, y}};
            dormer_plane(&frame, sides, 4, -hw, base, pitch, false);
            dormer_plane(&frame, front, mansard ? 4 : 3, 0, base, pitch, true);
            if (mansard) {
                V sides2[] = {{x, y}, {0, hw}, {0, end}, {x, mid}};
                V front2[] = {{x, y}, {-x, y}, {0, hw}};
                dormer_plane(&frame, sides2, 4, x, base + slope * inset, upper, false);
                dormer_plane(&frame, front2, 3, y, base + slope * inset, upper, true);
            }
        } else
            for (int i = 1; i < n; i++) {
                V prev = q[i - 1], cur = q[i];
                double m = (cur.y - prev.y) / fmax(.000001, cur.x - prev.x);
                double bx = i == 1 ? fmin(-hw, cur.x) : prev.x;
                V rect[] = {{prev.x, -eave},
                            {cur.x, -eave},
                            {cur.x, (base + cur.y - h) / k},
                            {prev.x, (base + prev.y - h) / k}};
                dormer_plane(&frame, rect, 4, bx, base + prev.y + m * (bx - prev.x), 12 * m, false);
            }
        push(hole, point(dormer_point(&frame, hw, (base - h) / k)));
        for (int i = 0; i < n - 1; i++)
            if (q[i].x > -hw + .00001)
                push(hole, point(dormer_point(&frame, -q[i].x, (base + q[i].y - h) / k)));
        push(hole, point(dormer_point(&frame, 0, end)));
        for (int i = n - 2; i >= 0; i--)
            if (q[i].x > -hw + .00001)
                push(hole, point(dormer_point(&frame, q[i].x, (base + q[i].y - h) / k)));
        push(hole, point(dormer_point(&frame, -hw, (base - h) / k)));
    }
    if (!count(planes) || !normalize_outline(hole)) {
        drop(result);
        return NULL;
    }
    Json *front = put(result, "front", node(ARRAY));
    push(front, point(v(-hw, h - 1.5)));
    push(front, point(v(hw, h - 1.5)));
    push(front, point(v(hw, plate)));
    if (!shed && !hipped) {
        for (int i = 1; i < n; i++)
            if (q[i].x > -hw + .00001) {
                double m = (q[i].y - q[i - 1].y) / fmax(.000001, q[i].x - q[i - 1].x);
                push(front, point(v(-q[i].x, base + q[i].y - square_depth(s, 12 * m))));
            }
        for (int i = count(front) - 2; i >= 3; i--) {
            V pt0 = xy(at(front, i));
            push(front, point(v(-pt0.x, pt0.y)));
        }
    }
    push(front, point(v(-hw, plate)));
    double ww = fmin(number(dm, "windowWidth", 36), hw * 2 - 11),
           wh = fmin(number(dm, "windowHeight", 30), height - 8);
    if (ww >= 8 && wh >= 8) {
        setnum(result, "windowWidth", ww);
        setnum(result, "windowHeight", wh);
        setnum(result, "sill", h + fmax(4, (height - wh) / 2));
    }
    return result;
}
static void update_cuts(Json *r, Json *hole) {
    if (!get(r, "childCuts") && count(get(r, "holes")) && !get(r, "cutouts"))
        put(r, "cutouts", copy(get(r, "holes")));
    setbool(r, "childCuts", true);
    push(ensure(r, "holes", ARRAY), hole);
}
bool refresh_children(Json *p) {
    Json *planes = get(p, "roofPlanes"), *dm = get(p, "dormers"), *sky = get(p, "skylights");
    if (count(dm) > 256 || count(sky) > 1024)
        return false;
    for (int i = count(planes) - 1; i >= 0; i--) {
        Json *r = at(planes, i);
        if (get(r, "dormerId")) {
            remove_at(planes, i);
            continue;
        }
        bool known = flag(r, "childCuts");
        if (!known)
            EACH (dm, j)
                if (is(at(dm, j), "planeId", id(r))) {
                    known = true;
                    break;
                }
        if (!known)
            EACH (sky, j)
                if (is(at(sky, j), "planeId", id(r))) {
                    known = true;
                    break;
                }
        if (known || get(r, "cutouts")) {
            if (count(get(r, "cutouts")))
                put(r, "holes", copy(get(r, "cutouts")));
            else
                unset(r, "holes");
            unset(r, "childCuts");
        }
    }
    EACH (dm, i) {
        Json *d = at(dm, i), *r = roof_at(p, text(d, "levelId"), pt(d, "at"), text(d, "planeId"));
        if (!r)
            continue;
        setstr(d, "planeId", id(r));
        Json *data = dormer_model(p, d, r);
        if (!data)
            continue;
        Json *roof = get(data, "planes");
        EACH (roof, j)
            push(planes, copy(at(roof, j)));
        update_cuts(r, copy(get(data, "hole")));
        drop(data);
    }
    EACH (sky, i) {
        Json *o = at(sky, i), *r = roof_at(p, text(o, "levelId"), pt(o, "center"), text(o, "planeId"));
        if (!r)
            continue;
        setstr(o, "planeId", id(r));
        V q[24];
        int n = sky_outline(o, r, q);
        Json *ring = node(ARRAY);
        for (int j = 0; j < n; j++)
            push(ring, point(rounded_point(q[j])));
        update_cuts(r, ring);
    }
    return true;
}

static void generate_now(const char *style) {
    select_one(NULL);
    bool fallback = false;
    bool ok = rebuild_roofs(plan(), style, &fallback);
    changed(ok);
    if (ok && fallback)
        notice(L"Some roof sections needed a regular hip roof. Check the wall pitches and gable settings.");
}
typedef struct {
    Json *draft;
    bool fallback, valid;
    uint64_t stamp;
    char depth[64], note[160];
} BuildRoof;
static void roof_field_state(HWND h, Json *changes, void *context) {
    BuildRoof *e = context;
    Json *s = copy(settings(plan()));
    merge_fields(s, changes);
    bool truss = is(s, "roofFraming", "trusses"), boxed = !is(s, "soffit", "sloped");
    enable_inspector_field(h, "roofHeelHeight", truss);
    enable_inspector_field(h, "roofRaiseOffPlate", !truss);
    enable_inspector_field(h, "roofFlushEave", boxed);
    enable_inspector_field(h, "roofGutterStyle", option(s, "gutters", true));
    enable_inspector_field(h, "roofRafterTailLength", flag(s, "roofRafterTails"));
    enable_inspector_field(h, "roofFriezeHeight", flag(s, "roofFrieze"));
    enable_inspector_field(h, "roofShadowBoardHeight", flag(s, "roofShadowBoards"));
    plan_length(e->depth, square_depth(s, number(s, "roofPitch", 6)), plan());
    refresh_inspector_field(h, "_verticalDepth");
    strcpy(e->note, boxed ? "Choose sloped soffits to show exposed rafter tails."
                          : "Tails extend under the open eaves.");
    refresh_inspector_field(h, "_tailInfo");
    drop(s);
}
static void apply_roof_height_rule(Json *s) {
    if (get(s, "_eaveRule")) {
        setbool(s, "roofSameEaves", is(s, "_eaveRule", "eaves"));
        setbool(s, "roofSameHeight", is(s, "_eaveRule", "walls"));
        unset(s, "_eaveRule");
    }
}
static void roof_example(HDC dc, RECT r, Json *options, void *context) {
    BuildRoof *e = context;
    bool build = flag(options, "_build");
    const char *style = build ? text(options, "style") : "keep";
    uint64_t stamp = json_stamp(0, options);
    if (!e->draft || stamp != e->stamp) {
        e->stamp = stamp;
        drop(e->draft);
        Json *work = e->draft = node(OBJECT);
        const char *sets[] = {"walls",      "wallTypes", "roomTags",  "roomTypes", "gableLines",
                              "roofPlanes", "levels",    "skylights", "dormers"};
        for (int i = 0; i < COUNT(sets); i++) {
            Json *items = get(plan(), sets[i]);
            if (items)
                put(work, sets[i], copy(items));
        }
        Json *s = put(work, "settings", copy(options));
        apply_roof_height_rule(s);
        if (is(s, "style", "flat"))
            setnum(s, "roofPitch", number(settings(plan()), "roofPitch", 6));
        e->valid = rebuild_roofs(work, style, &e->fallback) && refresh_children(work);
    }
    int save = SaveDC(dc);
    theme_fill(dc, &r, ui_palette.field);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, ui_palette.text);
    Json *p = e->draft, *planes = get(p, "roofPlanes"), *level = NULL;
    int generated = 0, kept = 0;
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (get(o, "dormerId"))
            continue;
        if (flag(o, "auto"))
            generated++;
        else
            kept++;
        if (!level || is(o, "levelId", level_id()))
            level = find_id(get(p, "levels"), text(o, "levelId"));
    }
    InflateRect(&r, -6, -6);
    if (!e->valid || !level) {
        DrawTextW(dc,
                  e->valid ? L"Close the exterior walls around a room to build a roof."
                           : L"These settings cannot generate a roof on this plan.",
                  -1, &r, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
    } else {
        wchar_t name[160], title[256];
        wide(name, COUNT(name), text(level, "name"));
        swprintf(title, COUNT(title), L"%ls\n%d automatic, %d retained", name, generated, kept);
        RECT top = r;
        int lines = DrawTextW(dc, title, -1, &top, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT);
        top = r;
        top.bottom = top.top + lines;
        DrawTextW(dc, title, -1, &top, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
        r.top = top.bottom + 4;
        const wchar_t *hint =
            e->fallback                               ? L"Some sections need a regular hip roof."
            : !build && !is(options, "style", "keep") ? L"Check Build roof planes now to apply this style."
            : !build && !flag(options, "autoRoof")    ? L"Preview only. Check Build roof planes now to build."
            : is(options, "style", "keep")            ? L"Using exterior wall settings."
                                                      : L"The style will update exterior wall settings.";
        RECT note = r;
        int height = DrawTextW(dc, hint, -1, &note, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT);
        note = r;
        note.top = note.bottom - height;
        DrawTextW(dc, hint, -1, &note, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
        r.bottom = note.top - 4;
        draw_roof_example(dc, r, p, id(level));
    }
    RestoreDC(dc, save);
}
static void build_options(void) {
    Json *s = settings(plan()), *temp = copy(s), *m = finish_choices(NULL, NULL);
    BuildRoof e = {0};
    const Setting f[] = {
        {L"Roof", "_build", L"Build roof planes now", CHECK_BOX},
        {L"Roof", "autoRoof", L"Auto rebuild roofs", CHECK_BOX},
        {L"Roof", "style", L"Roof style", CHOICE, 0, 0, 0,
         "keep=Use wall settings|hip=Hip|gable=Gable|dutch=Dutch "
         "gable|shed=Shed|gambrel=Gambrel|mansard=Mansard|saltbox=Saltbox|flat=Flat"},
        {L"Roof", "roofPitch", L"Pitch", ROOF_PITCH, 6, 0, 48},
        {L"Roof", "roofPitchDegrees", L"Pitch in degrees", CHECK_BOX},
        {L"Roof", "eaveOverhang", L"Eave overhang", DISTANCE, 18, 0, 1200},
        {L"Roof", "gableOverhang", L"Gable overhang", DISTANCE, 12, 0, 1200},
        {L"Roof", "roofRetainManual", L"Retain drawn planes", CHECK_BOX, 1},
        {L"Roof", "roofRetainEdited", L"Retain edited planes", CHECK_BOX, 1},
        {L"Roof height", "roofIgnoreTopFloor", L"Ignore top floor", CHECK_BOX},
        {L"Roof height", "roofMinAlcove", L"Minimum alcove size", DISTANCE, 24, 0, 1200},
        {L"Roof height", "_eaveRule", L"Match heights at", CHOICE, 0, 0, 0, "walls=Exterior walls|eaves=Eaves"},
        {L"Structure", "roofThickness", L"Assembly thickness", POSITIVE, 8.75, .1, 600},
        {L"Structure", "roofFraming", L"Framing", CHOICE, 0, 0, 0, "rafters=Rafters|trusses=Trusses"},
        {L"Structure", "rafterDepth", L"Rafter depth", POSITIVE, 7.25, .1, 600},
        {L"Structure", "roofRaiseOffPlate", L"Raise off plate", DISTANCE, 0, -120, 1200},
        {L"Structure", "roofHeelHeight", L"Truss heel height", DISTANCE, 0, 0, 1200},
        {L"Structure", "roofRaiseLower", L"Raise or lower all", DISTANCE, 0, -1200, 1200},
        {L"Structure", "_verticalDepth", L"Vertical structure depth", READ_FIELD, 0, 0, 0, e.depth},
        {L"Fascia", "fasciaHeight", L"Fascia height", POSITIVE, 7.25, .1, 120},
        {L"Fascia", "soffit", L"Soffit style", CHOICE, 0, 0, 0, "boxed=Boxed|sloped=Sloped"},
        {L"Fascia", "roofCut", L"Rafter cut", CHOICE, 0, 0, 0, "plumb=Plumb|square=Square"},
        {L"Fascia", "roofFlushEave", L"Flush eave", CHECK_BOX},
        {L"Fascia", "gutters", L"Gutters", CHECK_BOX, 1},
        {L"Fascia", "roofGutterStyle", L"Gutter style", CHOICE, 0, 0, 0, "k=K style|half-round=Half round"},
        {L"Details", "roofRidgeCaps", L"Ridge caps", CHECK_BOX, 1},
        {L"Details", "roofRafterTails", L"Exposed rafter tails", CHECK_BOX},
        {L"Details", "roofRafterTailLength", L"Tail length", DISTANCE, 8, 0, 120},
        {L"Details", "roofFrieze", L"Frieze board", CHECK_BOX},
        {L"Details", "roofFriezeHeight", L"Frieze height", POSITIVE, 7.25, .1, 120},
        {L"Details", "roofShadowBoards", L"Shadow boards", CHECK_BOX},
        {L"Details", "roofShadowBoardHeight", L"Shadow board height", POSITIVE, 3.5, .1, 120},
        {L"Details", "_tailInfo", L"Rafter tails", READ_FIELD, 0, 0, 0, e.note},
        {L"Materials", "roofMaterial", L"Roof surface", CHOICE, 0, 0, 0, "roof-shingle-charcoal", m},
        {L"Materials", "roofLowSlopeMaterial", L"Low-slope surface", CHOICE, 0, 0, 0, "roof-membrane-white", m},
        {L"Materials", "roofFasciaMaterial", L"Fascia", CHOICE, 0, 0, 0, "trim-white", m},
        {L"Materials", "roofSoffitMaterial", L"Soffit", CHOICE, 0, 0, 0, "trim-white", m},
        {L"Materials", "roofGutterMaterial", L"Gutter", CHOICE, 0, 0, 0, "trim-white", m},
        {L"Materials", "roofCeilingMaterial", L"Ceiling and shafts", CHOICE, 0, 0, 0, "paint-ceiling", m},
        {L"Supply", "roofSupply.edgeFlashing", L"Edge flashing", CHECK_BOX, 1},
        {L"Supply", "roofSupply.ridgeVent", L"Ridge ventilation", CHECK_BOX},
        {L"Supply", "roofSupply.dripEdgeEave", L"Eave drip edge", CHECK_BOX, 1},
        {L"Supply", "roofSupply.dripEdgeGable", L"Gable drip edge", CHECK_BOX, 1},
        {L"Supply", "roofSupply.valleyFlashing", L"Valley flashing", CHECK_BOX, 1}};
    setstr(temp, "style", "keep");
    setstr(temp, "_eaveRule",
           flag(temp, "roofSameEaves") || !option(temp, "roofSameHeight", true) ? "eaves" : "walls");
    Inspector ui = {
        L"Build Roof",
        temp,
        f,
        COUNT(f),
        .diagram = roof_example,
        .context = &e,
        .on_edit = roof_field_state,
        .help = L"Build roof planes over a closed exterior wall outline. Choose a roof style here, then use "
                L"the Roof panel of individual walls to set gables and pitches. Turn on automatic rebuilding "
                L"to follow wall edits. Use the retain options to keep manual or edited roof planes."};
    if (inspect_settings(&ui)) {
        char style[48];
        snprintf(style, sizeof style, "%s", text(temp, "style"));
        unset(temp, "style");
        bool build = flag(temp, "_build");
        if (SAME(style, "flat"))
            setnum(temp, "roofPitch", number(s, "roofPitch", 6));
        unset(temp, "_build");
        bool discard = false;
        Json *planes = get(plan(), "roofPlanes");
        if (build || flag(temp, "autoRoof"))
            EACH (planes, i) {
                Json *plane = at(planes, i);
                if (!flag(plane, "auto") && !retained(temp, plane))
                    discard = true;
            }
        if (!discard ||
            native_prompt(app.main,
                          L"Rebuilding will discard the unchecked categories of roof planes. Continue?",
                          L"Build Roof", MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES) {
            apply_roof_height_rule(temp);
            merge_fields(s, temp);
            if (build)
                generate_now(style);
            else
                changed(true);
        }
    }
    drop(e.draft);
    release_finish_choices(m);
    drop(temp);
}

// Project the outline onto the eave side of the baseline. Integrate the
// clipped edges in order so concave planes keep their signed area.
static double projected_eaves(Json *plane, double *perimeter) {
    Json *ring = get(plane, "outline");
    V origin = pt(plane, "baseA"), up = pt(plane, "up");
    double sum = 0, slope = num(plane, "pitch") / 12;
    *perimeter = 0;
    EACH (ring, i) {
        V a = sub(xy(at(ring, i)), origin), b = sub(xy(at(ring, (i + 1) % count(ring))), origin);
        double ra = dot(a, up), rb = dot(b, up);
        *perimeter += hypot(dist(a, b), slope * (rb - ra));
        if (ra >= 0 && rb >= 0)
            continue;
        if (ra > 0 || rb > 0) {
            V intersection = add(a, mul(sub(b, a), ra / (ra - rb)));
            if (ra > 0)
                a = intersection;
            else
                b = intersection;
        }
        sum += cross(a, b);
    }
    return fabs(sum) * .5;
}
static double plate_elevation(Json *plane) {
    V a = pt(plane, "baseA"), b = pt(plane, "baseB"), along = unit(sub(b, a));
    double span = dist(a, b), plate = -INFINITY;
    if (span < 1)
        return NAN;
    const char *level = text(plane, "levelId");
    Json *walls = get(plan(), "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", level))
            continue;
        V start = sub(pt(w, "a"), a), end = sub(pt(w, "b"), a), run = vec(w);
        double len = length(run);
        if (len < 1 || fabs(cross(along, unit(run))) > .03 ||
            fabs(fabs(cross(along, start)) - num(w, "thickness") * .5) > 1.5)
            continue;
        double s0 = dot(start, along), s1 = dot(end, along), l = fmin(s0, s1), r = fmax(s0, s1);
        if (r < -1 || l > span + 1)
            continue;
        double from = len * clamp((fmax(0, l) - s0) / (s1 - s0), 0, 1);
        double to = len * clamp((fmin(span, r) - s0) / (s1 - s0), 0, 1);
        plate = fmax(plate, fmax(wall_top(w, from), wall_top(w, to)));
    }
    return num(find_id(get(plan(), "levels"), level), "elevation") + plate;
}
static const char *const roof_dimensions[] = {"pitch",    "baseHeight", "ridge",     "fascia",
                                              "overhang", "raise",      "thickness", "_squareThickness"};
static const char *const height_locks[] = {"baseline", "ridge", "fascia", "pitch"};
typedef struct {
    int dimension, lock;
    double value;
} RoofChange;
typedef struct {
    Inspector *ui;
    Json *plane, *values;
    RoofChange *steps;
    int n;
    bool all, dirty;
    double raise;
    char plate[64], angle[64], perimeter[64], area[64], surface[64], eaves[64], eave_surface[64];
} RoofEdit;

static void roof_readings(RoofEdit *e, HWND h) {
    Json *o = e->plane;
    double pitch = num(o, "pitch"), sec = hypot(1, pitch / 12), perimeter;
    double over = projected_eaves(o, &perimeter);
    Units u = units(plan());
    format_area(e->area, fabs(polygon_signed_area(get(o, "outline"))), u);
    format_area(e->surface, roof_footprint_area(o) * sec, u);
    format_area(e->eaves, over, u);
    format_area(e->eave_surface, over * sec, u);
    plan_length(e->perimeter, perimeter, plan());
    snprintf(e->angle, sizeof e->angle, "%.2f degrees", atan(pitch / 12) * 180 / PI);
    if (h) {
        const char *names[] = {"_angle", "_perimeter", "_area", "_surface", "_eaves", "_eaveSurface"};
        for (int i = 0; i < COUNT(names); i++)
            refresh_inspector_field(h, names[i]);
    }
}
static void slope_values(RoofEdit *e, HWND h, Json *changes) {
    Json *o = e->plane;
    double lo, hi;
    plane_runs(o, &lo, &hi);
    double base = num(o, "baseHeight"), pitch = num(o, "pitch"), t = num(o, "thickness");
    double values[] = {pitch,    base, base + hi * pitch / 12,  base + lo * pitch / 12, fmax(0, -lo),
                       e->raise, t,    t / hypot(1, pitch / 12)};
    for (int i = 0; i < COUNT(values); i++) {
        const char *key = roof_dimensions[i];
        double shown = number(changes, key, num(e->values, key));
        setnum(e->values, key, values[i]);
        unset(changes, key);
        if (h && fabs(shown - values[i]) > 1e-7)
            refresh_inspector_field(h, key);
    }
    if (!visiting_specs())
        roof_readings(e, h);
}
static RoofChange slope_change(int dim, double value, const char *lock) {
    int index = 0;
    for (int i = 1; i < COUNT(height_locks); i++)
        if (SAME(lock, height_locks[i]))
            index = i;
    return (RoofChange){dim, index, value};
}
static bool apply_slope(Json *o, RoofChange c) {
    const char *key = roof_dimensions[c.dimension];
    if (SAME(key, "raise"))
        setnum(o, "baseHeight", num(o, "baseHeight") + c.value);
    else if (SAME(key, "_squareThickness"))
        setnum(o, "thickness", c.value * hypot(1, num(o, "pitch") / 12));
    else if (SAME(key, "thickness"))
        setnum(o, "thickness", c.value);
    else if (!change_plane(o, key, c.value, height_locks[c.lock]))
        return false;
    return isfinite(num(o, "baseHeight")) && fabs(num(o, "baseHeight")) <= 1e6 && num(o, "thickness") > 0 &&
           num(o, "thickness") <= 12000;
}
static void roof_changed(HWND h, Json *changes, void *context) {
    RoofEdit *e = context;
    e->ui->validation_error = NULL;
    const char *lock = text(get(changes, "lock") ? changes : e->values, "lock");
    const char *soffit = get(changes, "options.soffit") ? text(changes, "options.soffit")
                                                        : str(property(e->values, "options.soffit"));
    if (!*soffit)
        soffit = text(settings(plan()), "soffit");
    enable_inspector_field(h, "options.flushEave", !SAME(soffit, "sloped"));
    Json *work = NULL;
    double raise = e->raise;
    RoofChange batch[COUNT(roof_dimensions)];
    int n = 0;
    for (int i = 0; i < COUNT(roof_dimensions); i++) {
        const char *key = roof_dimensions[i];
        if (!get(changes, key))
            continue;
        double amount = num(changes, key);
        if (fabs(num(e->values, key) - amount) < 1e-7)
            continue;
        if (!work)
            work = copy(e->plane);
        if (SAME(key, "raise")) {
            raise = amount;
            amount -= e->raise;
        }
        RoofChange c = slope_change(i, amount, lock);
        if (!apply_slope(work, c)) {
            e->ui->validation_error = L"These heights would turn the roof over or exceed its limits. Check the "
                                      L"fixed height and pitch.";
            drop(work);
            return;
        }
        batch[n++] = c;
    }
    if (!work)
        return;
    if (e->all) {
        if (e->n + n > 512) {
            e->ui->validation_error = L"Apply this set of roof changes before making more edits.";
            drop(work);
            return;
        }
        // Replay only the edits the user entered. Each plane has its own
        // baseline, eave and ridge runs, and keeps its own fixed height.
        for (int i = 0; i < n; i++) {
            RoofChange c = batch[i], *last = e->n ? e->steps + e->n - 1 : NULL;
            if (last && last->dimension == c.dimension && last->lock == c.lock) {
                if (SAME(roof_dimensions[c.dimension], "raise"))
                    last->value += c.value;
                else
                    last->value = c.value;
            } else
                e->steps[e->n++] = c;
        }
    }
    drop(e->plane);
    e->plane = work;
    e->dirty = true;
    e->raise = raise;
    slope_values(e, h, changes);
    Json *geometry = put(changes, "_roofGeometry", node(OBJECT));
    const char *paths[] = {"baseHeight", "pitch", "thickness", "outline"};
    for (int i = 0; i < COUNT(paths); i++)
        put(geometry, paths[i], copy(get(work, paths[i])));
}
static void apply_roof_options(Json *plane, Json *changes) {
    Json *s = settings(plan()), *options = get(changes, "options");
    if (flag(changes, "reset"))
        unset(plane, "options");
    else if (options) {
        const char *names[] = {"soffit", "cut",          "flushEave",   "gutters",
                               "frieze", "shadowBoards", "rafterTails", "ridgeCaps"};
        const char *keys[] = {"soffit",     "roofCut",          "roofFlushEave",   "gutters",
                              "roofFrieze", "roofShadowBoards", "roofRafterTails", "roofRidgeCaps"};
        Json *result = ensure(plane, "options", OBJECT);
        for (int i = 0; i < COUNT(keys); i++) {
            Json *value = get(options, names[i]);
            if (!value)
                continue;
            const char *fallback = i ? "plumb" : "boxed";
            const char *base = *text(s, keys[i]) ? text(s, keys[i]) : fallback;
            bool same = i < 2 ? SAME(str(value), base)
                              : flag(options, names[i]) == option(s, keys[i], i == 3 || i == 7);
            if (same)
                unset(result, names[i]);
            else
                put(result, names[i], copy(value));
        }
        if (!count(result))
            unset(plane, "options");
    }
    if (get(changes, "material")) {
        const char *name = text(changes, "material");
        assign_surface(plan(), plane, "surface", is(plane, "material", name) ? "" : name);
    }
    if (get(changes, "framing"))
        setstr(plane, "framing", text(changes, "framing"));
    if (get(changes, "rafterDepth"))
        setnum(plane, "rafterDepth", num(changes, "rafterDepth"));
}

static bool plane_property(Json *o, bool all) {
    Json *temp = node(OBJECT), *m = finish_choices(NULL, NULL), *s = settings(plan()), *values = copy(o);
    const char *lock = *app.roof_preset.lock ? app.roof_preset.lock : "baseline";
    setstr(values, "lock", lock);
    const char *paint = surface_override(plan(), o, "surface");
    if (*paint || !*text(o, "material"))
        setstr(values, "material", *paint ? paint : roof_cover(s, num(o, "pitch")));
    if (!get(o, "framing"))
        setstr(values, "framing", is(s, "roofFraming", "trusses") ? "trusses" : "rafters");
    RoofEdit e = {.plane = copy(o), .values = values, .all = all};
    if (all)
        e.steps = resize(NULL, 512 * sizeof *e.steps);
    double plate = visiting_specs() ? NAN : plate_elevation(o);
    if (isfinite(plate))
        plan_length(e.plate, plate, plan());
    else
        strcpy(e.plate, "N/A");
    slope_values(&e, NULL, NULL);
    Setting f[] = {
        {L"General", "lock", L"Hold fixed", CHOICE, 0, 0, 0,
         "baseline=Baseline|ridge=Ridge|fascia=Fascia|pitch=Pitch"},
        {L"General", "pitch", L"Pitch", ROOF_PITCH, 6, 0, 120},
        {L"General", "baseHeight", L"Baseline height", DISTANCE, 0, -1e6, 1e6},
        {L"General", "ridge", L"Ridge height", DISTANCE, 0, -1e6, 1e6},
        {L"General", "fascia", L"Fascia height", DISTANCE, 0, -1e6, 1e6},
        {L"General", "overhang", L"Overhang from baseline", DISTANCE, 0, 0, 1200},
        {L"General", "raise", L"Raise or lower", DISTANCE, 0, -12000, 12000},
        {L"General", "roofPitchDegrees", L"Pitch in degrees", CHECK_BOX, flag(s, "roofPitchDegrees")},
        {L"General", "_angle", L"Angle", READ_FIELD, 0, 0, 0, e.angle},
        {L"Structure", "thickness", L"Vertical structure depth", POSITIVE, 8.75, .1, 1200},
        {L"Structure", "rafterDepth", L"Rafter or top chord depth", POSITIVE, number(s, "rafterDepth", 7.25),
         .1, 1200},
        {L"Structure", "framing", L"Framing", CHOICE, 0, 0, 0, "rafters=Rafters|trusses=Trusses"},
        {L"Structure", "material", L"Roof material", CHOICE, 0, 0, 0, NULL, m},
        {L"Structure", "_retainRoof", L"Retain roof framing", CHECK_BOX, frame_retained(plan(), FRAME_ROOF, o)},
        {L"Structure", "_squareThickness", L"Structure thickness", POSITIVE, 8.75, .5, 48},
        {L"Structure", "_plate", L"Top of plate", READ_FIELD, 0, 0, 0, e.plate},
        {L"Structure", "_edited", L"Mark as edited", CHECK_BOX, flag(o, "edited")},
        {L"Details", "options.soffit", L"Soffit style", CHOICE, is(s, "soffit", "sloped") ? 1 : 0, 0, 0,
         "boxed=Boxed|sloped=Sloped"},
        {L"Details", "options.cut", L"Rafter cut", CHOICE, is(s, "roofCut", "square") ? 1 : 0, 0, 0,
         "plumb=Plumb|square=Square"},
        {L"Details", "options.flushEave", L"Flush eave", CHECK_BOX, flag(s, "roofFlushEave")},
        {L"Details", "options.gutters", L"Gutters", CHECK_BOX, option(s, "gutters", true)},
        {L"Details", "options.frieze", L"Frieze", CHECK_BOX, flag(s, "roofFrieze")},
        {L"Details", "options.shadowBoards", L"Shadow boards", CHECK_BOX, flag(s, "roofShadowBoards")},
        {L"Details", "options.rafterTails", L"Rafter tails", CHECK_BOX, flag(s, "roofRafterTails")},
        {L"Details", "options.ridgeCaps", L"Ridge caps", CHECK_BOX, option(s, "roofRidgeCaps", true)},
        {L"Details", "reset", L"Use Build Roof defaults", CHECK_BOX},
        {L"Measurements", "_perimeter", L"Perimeter", READ_FIELD, 0, 0, 0, e.perimeter},
        {L"Measurements", "_area", L"Projected area", READ_FIELD, 0, 0, 0, e.area},
        {L"Measurements", "_surface", L"Roof surface area", READ_FIELD, 0, 0, 0, e.surface},
        {L"Measurements", "_eaves", L"Projected overhang area", READ_FIELD, 0, 0, 0, e.eaves},
        {L"Measurements", "_eaveSurface", L"Overhang area", READ_FIELD, 0, 0, 0, e.eave_surface}};
    if (!all && !flag(o, "auto") && !flag(o, "edited"))
        f[16] = (Setting){L"Structure", "_kind", L"Kind", READ_FIELD, 0, 0, 0, "Manual roof plane"};
    Inspector ui = {all ? L"Edit All Roof Planes" : L"Roof Plane Specification",
                    temp,
                    f,
                    COUNT(f),
                    .defaults = values,
                    .context = &e,
                    .on_edit = roof_changed};
    e.ui = &ui;
    bool apply = inspect_settings(&ui);
    if (apply) {
        bool ok = true;
        if (get(temp, "lock"))
            lock = text(temp, "lock");
        if (get(temp, "roofPitchDegrees"))
            setbool(s, "roofPitchDegrees", flag(temp, "roofPitchDegrees"));
        Json *planes = get(plan(), "roofPlanes");
        EACH (planes, i) {
            Json *plane = at(planes, i);
            if ((!all && plane != o) || get(plane, "dormerId") || (all && item_locked(plane)))
                continue;
            uint64_t original = json_stamp(0, plane);
            if (all) {
                for (int j = 0; j < e.n && ok; j++)
                    ok = apply_slope(plane, e.steps[j]);
            } else if (e.dirty)
                merge_fields(plane, get(temp, "_roofGeometry"));
            else if (visiting_specs()) {
                for (int j = 0; j < COUNT(roof_dimensions) && ok; j++) {
                    const char *key = roof_dimensions[j];
                    if (get(temp, key))
                        ok = apply_slope(plane, slope_change(j, num(temp, key), lock));
                }
            }
            if (!ok)
                break;
            apply_roof_options(plane, temp);
            if (get(temp, "_retainRoof") &&
                frame_retained(plan(), FRAME_ROOF, plane) != flag(temp, "_retainRoof")) {
                ok = retain_frame(plan(), FRAME_ROOF, plane, flag(temp, "_retainRoof"));
                if (!ok)
                    break;
            }
            if (json_stamp(0, plane) != original)
                mark_plane(plan(), plane);
            if (get(temp, "_edited") && (flag(plane, "auto") || flag(plane, "edited"))) {
                if (flag(temp, "_edited"))
                    mark_plane(plan(), plane);
                else {
                    setbool(plane, "auto", true);
                    unset(plane, "edited");
                }
            }
        }
        if (ok && !visiting_specs() && get(temp, "lock"))
            snprintf(app.roof_preset.lock, sizeof app.roof_preset.lock, "%s", lock);
        changed(ok);
    }
    free(e.steps);
    drop(e.plane);
    drop(values);
    release_finish_choices(m);
    drop(temp);
    return apply;
}

typedef struct {
    Json *item, *roof, *defaults;
    bool dormer;
    double last_pitch;
    char roof_text[160], fit[256];
} RoofOpening;
static void pitch_summary(char out[48], double pitch) {
    if (flag(settings(plan()), "roofPitchDegrees"))
        snprintf(out, 48, "%.2f degrees", atan(pitch / 12) * 180 / PI);
    else
        snprintf(out, 48, "%.5g in 12", pitch);
}
static void dormer_dimensions(HWND h, RoofOpening *e, Json *draft, Json *edits) {
    double def = dormer_pitch(draft), pitch = number(draft, "pitch", e->last_pitch);
    if (e->last_pitch != def && fabs(pitch - e->last_pitch) < 1e-7) {
        setnum(edits, "pitch", def);
        setnum(draft, "pitch", def);
        refresh_inspector_field(h, "pitch");
    }
    if (e->last_pitch != def) {
        const char *keys[] = {"upperPitch", "inFromEave"};
        bool mansard = is(draft, "type", "mansard");
        for (int i = 0; i < 2; i++)
            if (!get(draft, keys[i])) {
                setnum(e->defaults, keys[i], i ? (mansard ? 14 : 18) : (mansard ? 4 : 5));
                refresh_inspector_field(h, keys[i]);
            }
    }
    e->last_pitch = def;
    bool two = is(draft, "type", "mansard") || is(draft, "type", "gambrel");
    enable_inspector_field(h, "upperPitch", two);
    enable_inspector_field(h, "inFromEave", two);
    if (!e->roof)
        strcpy(e->fit, "Move the dormer onto a roof plane.");
    else if (num(e->roof, "pitch") < 2)
        strcpy(e->fit, "This roof is too flat for a dormer.");
    else if (is(draft, "type", "shed") && num(draft, "pitch") >= num(e->roof, "pitch") - 1)
        strcpy(e->fit, "A shed dormer needs a lower pitch than its roof.");
    else {
        Json *d = dormer_model(plan(), draft, e->roof);
        if (!d)
            strcpy(e->fit, "The dormer does not fit here.");
        else if (!is(d, "type", text(draft, "type")))
            snprintf(e->fit, sizeof e->fit, "Built as a %s dormer. Too short for hips.", text(d, "type"));
        else if (num(d, "wallHeight") < num(draft, "wallHeight") - .05 ||
                 num(d, "pitch") < num(draft, "pitch") - .05) {
            char high[64], slope[48];
            plan_length(high, num(d, "wallHeight"), plan());
            pitch_summary(slope, num(d, "pitch"));
            snprintf(e->fit, sizeof e->fit, "Built %s high at %s to stay under the ridge.", high, slope);
        } else
            strcpy(e->fit, "Fits at the specified height and pitch.");
        drop(d);
    }
    refresh_inspector_field(h, "_fit");
}
static void roof_opening_changed(HWND h, Json *edits, void *context) {
    RoofOpening *e = context;
    Json *draft = copy(e->item);
    merge_fields(draft, edits);
    if (e->dormer)
        dormer_dimensions(h, e, draft, edits);
    else {
        bool circle = is(draft, "shape", "circle"), hole = flag(draft, "hole");
        enable_inspector_field(h, "length", !circle);
        enable_inspector_field(h, "curb", !hole);
        enable_inspector_field(h, "_frame", !hole);
        enable_inspector_field(h, "_glass", !hole);
        if (circle && num(draft, "length") != num(draft, "width")) {
            setnum(edits, "length", num(draft, "width"));
            refresh_inspector_field(h, "length");
        }
    }
    drop(draft);
}
static void edit_roof_opening(Json *o, bool dormer) {
    Json *p = plan(), *values = copy(o), *changes = node(OBJECT),
         *m = finish_choices(dormer ? "Match exterior walls" : NULL, "");
    double dp = dormer_pitch(o);
    RoofOpening e = {.item = o, .dormer = dormer, .defaults = values, .last_pitch = dp};
    if (!visiting_specs()) {
        e.roof = roof_at(p, text(o, "levelId"), pt(o, dormer ? "at" : "center"), text(o, "planeId"));
        if (e.roof)
            pitch_summary(e.roof_text, num(e.roof, "pitch"));
        else
            strcpy(e.roof_text, "Move onto a roof plane.");
    }
    const char *fields[] = {"_walls", "_frame", "_glass"};
    for (int j = dormer ? 0 : 1; j < (dormer ? 1 : 3); j++) {
        const char *slot = fields[j] + 1, *name = surface_override(p, o, slot);
        if (!*name && !dormer)
            name = surface_default(app.lib, p, o, slot);
        setstr(values, fields[j], name);
    }
    const Setting f[] = {
        {L"Dormer", "type", L"Roof style", CHOICE, 0, 0, 0, DORMER_CHOICES},
        {L"Dormer", "width", L"Width", POSITIVE, 66, 12, 2400},
        {L"Dormer", "wallHeight", L"Wall height", POSITIVE, 48, 12, 1200},
        {L"Dormer", "pitch", L"Pitch", ROOF_PITCH, dp, .5, 120},
        {L"Dormer", "overhang", L"Overhang", DISTANCE, 6, 0, 240},
        {L"Dormer", "floating", L"Floating dormer", CHECK_BOX},
        {L"Dormer", "_roof", L"Roof pitch", READ_FIELD, 0, 0, 0, e.roof_text},
        {L"Dormer", "_fit", L"Fit", READ_FIELD, 0, 0, 0, e.fit},
        {L"Dormer", "_walls", L"Wall material", CHOICE, 0, 0, 0, NULL, m},
        {L"Upper pitch", "upperPitch", L"Pitch", ROOF_PITCH, is(o, "type", "mansard") ? 4 : 5, .5, 120},
        {L"Upper pitch", "inFromEave", L"In from eave", POSITIVE, is(o, "type", "mansard") ? 14 : 18, 1, 1200},
        {L"Window", "windowWidth", L"Width", DISTANCE, 36, 0, 1200},
        {L"Window", "windowHeight", L"Height", DISTANCE, 30, 0, 1200}};
    const Setting g[] = {{L"Skylight", "shape", L"Shape", CHOICE, 0, 0, 0, SKY_CHOICES},
                         {L"Skylight", "width", L"Width or diameter", POSITIVE, 24, 1, 2400},
                         {L"Skylight", "length", L"Length up slope", POSITIVE, 24, 1, 2400},
                         {L"Skylight", "curb", L"Curb height", DISTANCE, 5, 0, 1200},
                         {L"Skylight", "shaft", L"Create shaft to room below", CHECK_BOX},
                         {L"Skylight", "hole", L"Roof hole only", CHECK_BOX},
                         {L"Skylight", "_roof", L"Roof pitch", READ_FIELD, 0, 0, 0, e.roof_text},
                         {L"Materials", "_frame", L"Frame", CHOICE, 0, 0, 0, NULL, m},
                         {L"Materials", "_glass", L"Glass", CHOICE, 0, 0, 0, NULL, m}};
    Inspector ui = {dormer ? L"Dormer Specification" : L"Skylight Specification",
                    changes,
                    dormer ? f : g,
                    dormer ? COUNT(f) : COUNT(g),
                    .defaults = values,
                    .on_edit = roof_opening_changed,
                    .context = &e};
    if (inspect_settings(&ui)) {
        bool ok = true;
        for (int i = 0; i < COUNT(fields); i++) {
            if (!get(changes, fields[i]))
                continue;
            const char *slot = fields[i] + 1, *val = text(changes, fields[i]);
            if (!dormer && SAME(val, surface_default(app.lib, p, o, slot)))
                val = "";
            ok = assign_surface(p, o, slot, val) && ok;
            unset(changes, fields[i]);
        }
        double old = number(o, "pitch", dp);
        merge_fields(o, changes);
        if (dormer && visiting_specs())
            update_dormer_pitch(o, dp, old);
        if (!dormer && is(o, "shape", "circle"))
            setnum(o, "length", num(o, "width"));
        changed(ok);
    }
    drop(values);
    drop(changes);
    release_finish_choices(m);
}

bool roof_specification(Json *o) {
    if (!o)
        return false;
    Json *p = plan();
    if (find_id(get(p, "roofPlanes"), id(o)) == o) {
        if (get(o, "dormerId"))
            o = find_id(get(p, "dormers"), text(o, "dormerId"));
        else {
            plane_property(o, false);
            return true;
        }
    }
    if (!o)
        return false;
    bool dormer = find_id(get(p, "dormers"), id(o)) == o, sky = find_id(get(p, "skylights"), id(o)) == o;
    if (!sky && !dormer && find_id(get(p, "gableLines"), id(o)) != o)
        return false;
    if (dormer || sky)
        edit_roof_opening(o, dormer);
    else {
        const Setting h[] = {
            {L"Gable", "pitch", L"Pitch", ROOF_PITCH, number(settings(p), "roofPitch", 6), .5, 120},
            {L"Gable", "overhang", L"Overhang", DISTANCE, number(settings(p), "gableOverhang", 12), 0, 1200}};
        Inspector ui = {L"Gable Line", o, h, COUNT(h)};
        if (inspect_settings(&ui))
            changed(true);
    }
    return true;
}
/* Use the same mitered footprint as the roof generator. Ceiling planes
   instead start on a room's inside face. */
static bool plan_border(int i, Border *e) {
    Stretch s = app.faces.edge[i];
    bool left = covered_room(plan(), &app.faces, s.left, false),
         right = covered_room(plan(), &app.faces, s.right, false);
    if (left == right)
        return false;
    *e = (Border){.a = left ? s.a : s.b, .b = left ? s.b : s.a, .wall = s.wall};
    return true;
}
static void plane_pick(V q, V a, V b, double *corner, double *edge, V *out) {
    double d = dist(q, a);
    if (d < *corner) {
        *corner = d;
        *out = a;
        *edge = 0;
        return;
    }
    if (!*edge)
        return;
    double t = dist(q, closest(q, a, b));
    if (t < *edge) {
        V dir = unit(sub(b, a));
        *out = add(a, mul(dir, clamp(round(dot(sub(q, a), dir)), 0, dist(a, b))));
        *edge = t;
    }
}
bool plane_snap(V q, bool ceiling, V *out) {
    double radius = 10 / fmax(.01, tool_zoom()), corner = radius, edge = radius * .8;
    if (ceiling) {
        for (int i = 0; i < app.faces.n; i++) {
            Room *r = app.faces.room + i;
            for (int j = 0; j < r->n; j++)
                plane_pick(q, r->p[j], r->p[(j + 1) % r->n], &corner, &edge, out);
        }
    } else {
        for (int i = 0; i < app.faces.edges; i++) {
            Border e;
            if (!plan_border(i, &e))
                continue;
            V offset = mul(perp(edge_dir(e)), num(e.wall, "thickness") * -.5);
            V x = add(e.a, offset), y = add(e.b, offset);
            if (dist(q, closest(q, x, y)) > radius + num(e.wall, "thickness") * 3)
                continue;
            for (int j = 0; j < app.faces.edges; j++) {
                if (j == i)
                    continue;
                Stretch t = app.faces.edge[j];
                if (dist(t.a, e.a) > .01 && dist(t.b, e.a) > .01 && dist(t.a, e.b) > .01 &&
                    dist(t.b, e.b) > .01)
                    continue;
                Border other;
                if (!plan_border(j, &other))
                    continue;
                if (dist(other.b, e.a) < .01)
                    x = border_corner(other, e);
                if (dist(other.a, e.b) < .01)
                    y = border_corner(e, other);
            }
            plane_pick(q, x, y, &corner, &edge, out);
        }
    }
    return corner < radius || edge < radius * .8;
}
V gable_target(V a, V b, bool freehand) {
    if (freehand)
        return b;
    double best = 160;
    V p = b;
    for (int i = 0; i < app.faces.edges; i++) {
        Border e;
        if (!plan_border(i, &e) || dist(e.a, e.b) < 1)
            continue;
        V dir = edge_dir(e), offset = mul(perp(dir), -num(e.wall, "thickness") * .5);
        double d = dist(a, closest(a, add(e.a, offset), add(e.b, offset)));
        if (d >= best)
            continue;
        best = d;
        p = add(a, mul(dir, dot(sub(b, a), dir)));
    }
    return rounded_point(p);
}

static Json *manual_plane(V a, V b, V q) {
    double d = dist(a, b);
    if (d < 6)
        return NULL;
    V u = perp(unit(sub(b, a)));
    double h = dot(sub(q, a), u);
    if (h < 0) {
        u = mul(u, -1);
        h = -h;
    }
    if (h < 6)
        return NULL;
    Json *p = plan(), *s = settings(p), *ring = node(ARRAY);
    double over = plane_overhang(), pitch = plane_pitch();
    push(ring, point(sub(a, mul(u, over))));
    push(ring, point(sub(b, mul(u, over))));
    push(ring, point(add(b, mul(u, h))));
    push(ring, point(add(a, mul(u, h))));
    if (!normalize_outline(ring)) {
        drop(ring);
        return NULL;
    }
    Json *l = floor_data();
    double z =
        num(l, "elevation") + num(l, "height") + square_depth(s, number(s, "roofPitch", 6)) + rise_allowance(s);
    Json *w = nearest_wall(center_of(a, b), 18, NULL);
    if (w)
        z += wall_top(w, dist(pt(w, "a"), closest(center_of(a, b), pt(w, "a"), pt(w, "b")))) - num(l, "height");
    Json *under = roof_at(p, level_id(), a, NULL);
    if (under)
        z = roof_z(under, a);
    Json *o = roof_data(s, level_id(), a, b, u, z, pitch, ring), *r = create(p, "roofPlanes", level_id());
    merge_fields(r, o);
    drop(o);
    setbool(r, "auto", false);
    return r;
}
double dormer_pitch(Json *o) {
    return is(o, "type", "shed")      ? 3
           : is(o, "type", "gambrel") ? 16
           : is(o, "type", "mansard") ? 20
           : is(o, "type", "barrel")  ? 12
                                      : 8;
}
void update_dormer_pitch(Json *o, double old_default, double old_pitch) {
    if (o && old_pitch == old_default && dormer_pitch(o) != old_default &&
        number(o, "pitch", old_pitch) == old_pitch)
        setnum(o, "pitch", dormer_pitch(o));
}
double plane_pitch(void) {
    if (app.variant == CEILING_PLANE)
        return app.roof_preset.ceiling_pitch_set ? app.roof_preset.ceiling_pitch
                                                 : clamp(number(settings(plan()), "roofPitch", 6), 0, 24);
    return app.roof_preset.pitch_set ? app.roof_preset.pitch : number(settings(plan()), "roofPitch", 6);
}
double plane_overhang(void) {
    return app.roof_preset.overhang_set ? app.roof_preset.overhang
                                        : number(settings(plan()), "eaveOverhang", 18);
}
bool roof_placement(void) {
    return app.variant == DORMER || app.variant == FLOAT_DORMER || app.variant == SKY_LIGHT ||
           app.variant == ROOF_HOLE || app.variant == ROOF_PLANE || app.variant == CEILING_PLANE;
}
static void edit_roof_preset(bool reset) {
    bool plane = app.variant == ROOF_PLANE || app.variant == CEILING_PLANE;
    bool dormer = app.variant == DORMER || app.variant == FLOAT_DORMER;
    if (dormer) {
        if (!reset)
            plan_defaults(L"Dormer");
        return;
    }
    if (!roof_placement())
        return;
    if (reset) {
        if (app.variant == CEILING_PLANE)
            app.roof_preset.ceiling_pitch_set = false;
        else if (plane) {
            app.roof_preset.pitch_set = false;
            app.roof_preset.overhang_set = false;
        } else {
            app.roof_preset.shape[0] = 0;
            app.roof_preset.shaft = false;
        }
    } else {
        Json *o = node(OBJECT);
        const Setting pf[] = {{L"Plane", "pitch", L"Pitch", ROOF_PITCH, plane_pitch(), 0,
                               app.variant == CEILING_PLANE ? 24 : 120},
                              {L"Plane", "overhang", L"Eave overhang", DISTANCE, plane_overhang(), 0, 1200}};
        const Setting sf[] = {
            {L"Opening", "shape", L"Shape", CHOICE, 0, 0, 0, SKY_CHOICES},
            {L"Opening", "shaft", L"Create shaft to room below", CHECK_BOX, app.roof_preset.shaft}};
        if (!plane && *app.roof_preset.shape)
            setstr(o, "shape", app.roof_preset.shape);
        Inspector ui = {app.variant == ROOF_PLANE      ? L"New Roof Planes"
                        : app.variant == CEILING_PLANE ? L"New Ceiling Planes"
                        : app.variant == SKY_LIGHT     ? L"New Skylights"
                                                       : L"New Roof Holes",
                        o, plane ? pf : sf, plane ? app.variant == ROOF_PLANE ? COUNT(pf) : 1 : COUNT(sf)};
        if (inspect_settings(&ui)) {
            if (get(o, "pitch") && app.variant == CEILING_PLANE) {
                app.roof_preset.ceiling_pitch = num(o, "pitch");
                app.roof_preset.ceiling_pitch_set = true;
            } else if (get(o, "pitch")) {
                app.roof_preset.pitch = num(o, "pitch");
                app.roof_preset.pitch_set = true;
            }
            if (get(o, "overhang")) {
                app.roof_preset.overhang = num(o, "overhang");
                app.roof_preset.overhang_set = true;
            }
            if (get(o, "shape"))
                snprintf(app.roof_preset.shape, sizeof app.roof_preset.shape, "%s", text(o, "shape"));
            if (get(o, "shaft"))
                app.roof_preset.shaft = flag(o, "shaft");
        }
        drop(o);
    }
    update_ui();
    redraw();
}
Json *roof_draft(V a, V b, Json **plane) {
    Json *r = roof_at(plan(), level_id(), a, NULL);
    if (plane)
        *plane = r;
    bool dormer = app.variant == DORMER || app.variant == FLOAT_DORMER;
    if (!r || (dormer && num(r, "pitch") < 2) ||
        (!dormer && app.variant != SKY_LIGHT && app.variant != ROOF_HOLE))
        return NULL;
    Json *o = node(OBJECT);
    setstr(o, "levelId", level_id());
    setstr(o, "planeId", id(r));
    if (dormer) {
        Json *defaults = get(settings(plan()), "roofDormerDefaults");
        const char *kind = text(defaults, "type");
        if (!is(defaults, "type", "hip") && !is(defaults, "type", "shed") && !is(defaults, "type", "mansard") &&
            !is(defaults, "type", "barrel") && !is(defaults, "type", "gambrel"))
            kind = "gable";
        setpt(o, "at", a);
        setstr(o, "type", kind);
        setbool(o, "floating", app.variant == FLOAT_DORMER);
        const struct {
            const char *name;
            double initial, lo, hi;
        } fields[] = {
            {"width", 66, 24, 360},    {"wallHeight", 48, 18, 144}, {"pitch", dormer_pitch(o), .5, 24},
            {"overhang", 6, 0, 36},    {"windowWidth", 36, 0, 240}, {"windowHeight", 30, 0, 120},
            {"upperPitch", 5, .5, 24}, {"inFromEave", 18, 2, 120}};
        for (int i = 0; i < COUNT(fields); i++) {
            const char *key = fields[i].name;
            if (i >= 6 && !get(defaults, key))
                continue;
            setnum(o, key, clamp(number(defaults, key, fields[i].initial), fields[i].lo, fields[i].hi));
        }
    } else {
        bool drag = dist(a, b) >= 6, hole = app.variant == ROOF_HOLE;
        V d = sub(b, a), up = pt(r, "up");
        double w = drag ? fmax(8, round(fabs(dot(d, perp(up))))) : 24;
        double h = drag ? fmax(8, round(fabs(dot(d, up)) * hypot(1, num(r, "pitch") / 12))) : 24;
        setpt(o, "center", drag ? center_of(a, b) : a);
        setstr(o, "shape", *app.roof_preset.shape ? app.roof_preset.shape : "rect");
        setnum(o, "width", w);
        setnum(o, "length", is(o, "shape", "circle") ? w : h);
        if (!hole)
            setnum(o, "curb", 5);
        setbool(o, "hole", hole);
        setbool(o, "shaft", app.roof_preset.shaft);
    }
    return o;
}
static void place_roof_opening(V a, V b) {
    bool dormer = app.variant == DORMER || app.variant == FLOAT_DORMER;
    Json *draft = roof_draft(a, b, NULL);
    if (!draft) {
        notice(dormer ? L"Place the dormer on a roof with a pitch of at least 2 in 12."
                      : L"Draw inside a roof plane.");
        return;
    }
    Json *o = create(plan(), dormer ? "dormers" : "skylights", level_id());
    merge_fields(o, draft);
    drop(draft);
    select_one(o);
    changed(true);
}
bool roof_draw(V a, V b) {
    Json *p = plan();
    if (app.variant == ROOF_PLANE || app.variant == CEILING_PLANE) {
        if (dist(a, b) >= 6) {
            unset(app.tool_options, "firstPt");
            setpt(app.tool_options, "a", a);
            setpt(app.tool_options, "b", b);
        } else if (!plane_pending())
            setpt(app.tool_options, "firstPt", a);
        redraw();
        status();
        return true;
    }
    if (app.variant == GABLE_LINE) {
        b = gable_target(a, b, app.drag_ctrl || keydown(VK_CONTROL));
        bool pending = get(app.tool_options, "firstPt") != NULL;
        unset(app.tool_options, "firstPt");
        if (dist(a, b) < 12) {
            if (!pending)
                setpt(app.tool_options, "firstPt", a);
            status();
            redraw();
            return true;
        }
        Json *g = create(p, "gableLines", level_id());
        setpt(g, "a", a);
        setpt(g, "b", b);
        select_one(g);
        changed(true);
        return true;
    }
    if (app.variant == SKY_LIGHT || app.variant == ROOF_HOLE) {
        place_roof_opening(a, b);
        return true;
    }
    return false;
}
static Json *join_target(V p, Json *first, bool reference) {
    double best = 18 / fmax(tool_zoom(), .01);
    Json *planes = get(plan(), "roofPlanes"), *result = NULL;
    EACH (planes, i) {
        Json *r = at(planes, i);
        if (r == first || !here(r) || get(r, "dormerId") || !object_visible(plan(), r, "roof", false) ||
            (!reference && item_locked(r)))
            continue;
        Json *ring = get(r, "outline");
        double distance = INFINITY;
        EACH (ring, j) {
            V a = xy(at(ring, j)), b = xy(at(ring, (j + 1) % count(ring)));
            distance = fmin(distance, dist(closest(p, a, b), p));
        }
        if (reference) {
            if ((distance <= 2 || in_outline(ring, p)) &&
                (!result || num(r, "baseHeight") > num(result, "baseHeight")))
                result = r;
        } else if (distance < best) {
            best = distance;
            result = r;
        }
    }
    return result;
}
bool roof_click(V p) {
    Json *data = app.tool_options;
    if (app.variant == ROOF_PLANE && get(data, "a")) {
        Json *o = manual_plane(pt(data, "a"), pt(data, "b"), p);
        if (o) {
            unset(data, "a");
            unset(data, "b");
            select_one(o);
            changed(true);
        }
        return true;
    }
    if (app.variant == ROOF_JOIN_TOOL || app.variant == JOIN_ROOFS) {
        Json *first = find_id(get(plan(), "roofPlanes"), text(data, "first"));
        bool reference = flag(data, "selected");
        if (get(data, "first") &&
            (!first || !here(first) || item_locked(first) || !object_visible(plan(), first, "roof", false))) {
            set_tool(SELECT_TOOL);
            select_one(NULL);
            status();
            redraw();
            return true;
        }
        Json *r = join_target(p, first, reference);
        if (!r) {
            if (app.status && reference)
                SetWindowTextW(app.status, L"Click inside another roof plane on this floor.");
            return true;
        }
        if (!first) {
            select_one(r);
            setstr(data, "first", id(r));
            setpt(data, "at", p);
            status();
            redraw();
            return true;
        }
        // With a selection only the selected plane changes. With no selection
        // the user can nominate two edges to extend or trim together.
        if (reference ? meet_planes(first, r, p, NULL) : join_roofs(first, r, pt(data, "at"), p)) {
            mark_plane(plan(), first);
            if (!reference)
                mark_plane(plan(), r);
            set_tool(SELECT_TOOL);
            select_one(reference ? first : r);
            changed(true);
        } else
            notice(
                L"Choose two roof planes that can meet at the same height. Parallel planes cannot be joined.");
        return true;
    }
    if (app.variant == DORMER || app.variant == FLOAT_DORMER) {
        place_roof_opening(p, p);
        return true;
    }
    return false;
}

typedef struct {
    Json *opening, *wall;
    V outside;
    double lo, hi;
} GableSpan;
static int by_wall_offset(const void *a, const void *b) {
    const GableSpan *x = a, *y = b;
    int order = strcmp(id(x->wall), id(y->wall));
    if (order)
        return order;
    return (x->lo > y->lo) - (x->lo < y->lo);
}
bool gable_openings(bool remove) {
    if (!remove && layer_locked("roof-gable-lines"))
        return false;
    Json *p = plan(), *lines = get(p, "gableLines"), *covered = node(OBJECT);
    int n = 0;
    GableSpan *spans = resize(NULL, (size_t)(selection_count() + 1) * sizeof(GableSpan));
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i), *w = host(p, o);
        if (!w || find_id(get(p, "openings"), id(o)) != o || item_locked(o))
            continue;
        V normal = {0};
        if (!remove &&
            (flag(get(w, "roof"), "gable") || length(vec(w)) < 1 || !roof_edge(w, num(o, "offset"), &normal)))
            continue;
        double x = num(o, "offset"), margin = num(o, "width") * .5 + 12;
        spans[n++] = (GableSpan){o, w, normal, x - margin, x + margin};
        setbool(covered, id(o), true);
    }
    bool edited = false;
    for (int j = count(lines) - 1; j >= 0; j--) {
        Json *g = at(lines, j);
        Json *more = get(g, "otherOpeningIds");
        bool hit = flag(covered, text(g, "openingId"));
        EACH (more, k)
            if (flag(covered, str(at(more, k))))
                hit = true;
        if (!hit)
            continue;
        if (item_locked(g)) {
            for (int i = 0; i < n; i++)
                if (gable_covers(g, id(spans[i].opening)))
                    spans[i].opening = NULL;
        } else {
            erase(p, g);
            edited = true;
        }
    }
    if (!remove) {
        int used = 0;
        for (int i = 0; i < n; i++)
            if (spans[i].opening)
                spans[used++] = spans[i];
        n = used;
        qsort(spans, (size_t)n, sizeof *spans, by_wall_offset);
        for (int i = 0; i < n;) {
            GableSpan part = spans[i++];
            int rest = i;
            while (i < n && part.wall == spans[i].wall && dot(part.outside, spans[i].outside) > .99 &&
                   spans[i].lo - part.hi + 24 <= 30) {
                part.hi = fmax(part.hi, spans[i].hi);
                i++;
            }
            V shift = mul(part.outside, num(part.wall, "thickness") * .5 + 1);
            Json *line = create(p, "gableLines", text(part.wall, "levelId"));
            setstr(line, "openingId", id(part.opening));
            if (i > rest) {
                Json *others = put(line, "otherOpeningIds", node(ARRAY));
                for (int k = rest; k < i; k++)
                    push(others, string_value(id(spans[k].opening)));
            }
            setpt(line, "a", rounded_point(add(along(part.wall, part.lo), shift)));
            setpt(line, "b", rounded_point(add(along(part.wall, part.hi), shift)));
            edited = true;
        }
    }
    free(spans);
    drop(covered);
    return edited;
}
/* A wall split for a joint or opening can still carry a single gable. */
static bool set_gable_run(bool gable) {
    Json *walls = get(plan(), "walls");
    if (!count(walls) || !selection_count())
        return false;
    int n = 0;
    Json **list = resize(NULL, (size_t)count(walls) * sizeof *list);
    unsigned char *seen = resize(NULL, (size_t)count(walls));
    EACH (walls, i) {
        Json *w = at(walls, i);
        seen[i] = !here(w) || item_locked(w);
        if (!seen[i] && selected(w) && roof_edge(w, -1, NULL)) {
            list[n++] = w;
            seen[i] = 1;
        }
    }
    if (n != selection_count()) {
        free(list);
        free(seen);
        return false;
    }
    for (int j = 0; j < n; j++) {
        Json *w = list[j], *r = ensure(w, "roof", OBJECT);
        V a = pt(w, "a"), b = pt(w, "b"), axis = unit(vec(w));
        unset(r, "dutch");
        unset(r, "shedHigh");
        unset(r, "extendDown");
        if (gable)
            setbool(r, "gable", true);
        else {
            unset(r, "gable");
            unset(r, "roofReturn");
        }
        if (!count(r))
            unset(w, "roof");
        EACH (walls, i) {
            if (seen[i])
                continue;
            Json *t = at(walls, i);
            V c = pt(t, "a"), d = pt(t, "b");
            if (dist(a, c) >= .5 && dist(a, d) >= .5 && dist(b, c) >= .5 && dist(b, d) >= .5)
                continue;
            if (fabs(cross(axis, unit(vec(t)))) >= .01 || fabs(cross(axis, sub(c, a))) >= .5 ||
                fabs(cross(axis, sub(d, a))) >= .5 || !roof_edge(t, -1, NULL))
                continue;
            list[n++] = t;
            seen[i] = 1;
        }
    }
    free(seen);
    free(list);
    return true;
}
Json *editable_roof(bool deleting) {
    Json *p = plan(), *first = NULL;
    Json *sets[] = {get(p, "roofPlanes"), get(p, "skylights"), get(p, "dormers")};
    for (int k = 0; k < COUNT(sets); k++) {
        if (k && (!deleting || !first || !count(get(p, "layerLocks"))))
            break;
        EACH (sets[k], i) {
            Json *o = at(sets[k], i);
            if (item_locked(o)) {
                if (deleting)
                    return NULL;
                continue;
            }
            if (k == 0 && !get(o, "dormerId")) {
                if (!deleting || !count(get(p, "layerLocks")))
                    return o;
                if (!first)
                    first = o;
            }
        }
    }
    return first;
}
bool roof_command(int cmd) {
    Json *p = plan(), *s = settings(p), *planes = get(p, "roofPlanes");
    switch (cmd) {
    case ROOF:
        build_options();
        break;
    case REBUILD_ROOF:
        generate_now(NULL);
        break;
    case AUTO_ROOF:
        setbool(s, "autoRoof", !flag(s, "autoRoof"));
        select_one(NULL);
        changed(true);
        break;
    case DELETE_ROOF:
        if (!editable_roof(true))
            break;
        if (native_prompt(app.main,
                          L"Delete automatic and manually drawn roof planes and their dormers and skylights?",
                          L"Delete Roof Planes", MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES) {
            select_one(NULL);
            setbool(s, "autoRoof", false);
            const char *sets[] = {"skylights", "dormers", "roofPlanes"};
            for (int j = 0; j < COUNT(sets); j++) {
                Json *set = get(p, sets[j]);
                for (int i = count(set) - 1; i >= 0; i--)
                    erase(p, at(set, i));
            }
            changed(true);
        }
        break;
    case EDIT_ROOFS: {
        Json *r = editable_roof(false);
        if (r)
            plane_property(r, true);
        break;
    }
    case NEW_ROOF_OPTIONS:
    case RESET_ROOF_OPTIONS:
        edit_roof_preset(cmd == RESET_ROOF_OPTIONS);
        break;
    case DORMER_DEFAULTS:
        plan_defaults(L"Dormer");
        break;
    case ROOF_PLANE:
        if (flag(s, "autoRoof")) {
            if (native_prompt(app.main, L"Turn off automatic rebuilding to draw roof planes manually?",
                              L"Roof Plane", MB_YESNO | MB_ICONQUESTION) != IDYES)
                break;
            setbool(s, "autoRoof", false);
            changed(true);
        }
        start_variant(LINE_TOOL, cmd, node(OBJECT));
        break;
    case GABLE_LINE:
        start_variant(LINE_TOOL, cmd, node(OBJECT));
        break;
    case ROOF_JOIN_TOOL:
    case JOIN_ROOFS: {
        Json *first = selection_count() == 1 && find_id(planes, id(app.sel)) == app.sel ? app.sel : NULL;
        if (first && (get(first, "dormerId") || !here(first) || item_locked(first) ||
                      !object_visible(p, first, "roof", false)))
            break;
        Json *options = node(OBJECT);
        if (first) {
            setstr(options, "first", id(first));
            setbool(options, "selected", true);
        }
        start_variant(LINE_TOOL, cmd, options);
        if (first) {
            select_one(first);
            status();
            redraw();
        }
        break;
    }
    case SKY_LIGHT:
    case ROOF_HOLE:
    case DORMER:
    case FLOAT_DORMER:
        start_variant(RECT_TOOL, cmd, NULL);
        break;
    case GABLE_WINDOW:
    case REMOVE_GABLE:
        if (gable_openings(cmd == REMOVE_GABLE))
            changed(true);
        else
            notice(L"Select a door or window on an exterior wall.");
        break;
    case GABLE_WALLS:
    case HIP_WALLS:
        if (set_gable_run(cmd == GABLE_WALLS))
            changed(true);
        else
            notice(L"Select one or more exterior walls.");
        break;
    default:
        return false;
    }
    return true;
}

/* Plan, perspective, framing and takeoff must agree about shared roof edges. */
bool roof_option(Json *s, Json *r, const char *key) {
    char path[64];
    snprintf(path, sizeof path, "roof%c%s", key[0] - 'a' + 'A', key + 1);
    const char *k = SAME(key, "gutters") ? key : path;
    return option(get(r, "options"), key, option(s, k, SAME(key, "ridgeCaps") || SAME(key, "gutters")));
}
static int roof_line_order(const void *lhs, const void *rhs) {
    const RoofLine *a = lhs, *b = rhs;
    double dx = fmin(a->a.x, a->b.x) - fmin(b->a.x, b->b.x);
    if (fabs(dx) > 0)
        return dx < 0 ? -1 : 1;
    double dy = fmin(a->a.y, a->b.y) - fmin(b->a.y, b->b.y);
    if (fabs(dy) > 0)
        return dy < 0 ? -1 : 1;
    return strcmp(id(a->plane), id(b->plane));
}
static bool partnered(RoofLine a, RoofLine b) {
    if (a.plane == b.plane || fabs(dot(sub(b.a, a.a), a.out)) > .05 || fabs(dot(sub(b.b, a.a), a.out)) > .05)
        return false;
    V d = perp(a.out);
    double x = dot(sub(b.a, a.a), d), y = dot(sub(b.b, a.a), d);
    double lo = fmax(0, fmin(x, y)), hi = fmin(dist(a.a, a.b), fmax(x, y));
    if (hi - lo < .9 * fmax(dist(a.a, a.b), dist(b.a, b.b)))
        return false;
    V u = add(a.a, mul(d, lo)), v0 = add(a.a, mul(d, hi));
    return fabs(roof_z(a.plane, u) - roof_z(b.plane, u)) < .5 &&
           fabs(roof_z(a.plane, v0) - roof_z(b.plane, v0)) < .5;
}
static bool on_another(RoofLine line, Json *planes) {
    V m = center_of(line.a, line.b);
    double h = (line.ha + line.hb) * .5;
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (o == line.plane || !is(o, "levelId", text(line.plane, "levelId")) || fabs(roof_z(o, m) - h) >= .75)
            continue;
        Json *ring = get(o, "outline");
        if (fabs(roof_z(o, line.a) - line.ha) < .75 && fabs(roof_z(o, line.b) - line.hb) < .75 &&
            in_outline(ring, m) && in_outline(ring, line.a) && in_outline(ring, line.b))
            return true;
    }
    return false;
}
static void wall_at_line(Json *p, Json *level, RoofLine *line) {
    Json *walls = get(p, "walls"), *l = get(p, "levels"), *o = line->plane;
    V mid = center_of(line->a, line->b);
    double best = 1e30;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (is(w, "kind", "divider") || fabs(dot(unit(vec(w)), line->out)) > .05)
            continue;
        double t = num(w, "thickness") * .5;
        double offset = dot(sub(mid, pt(w, "a")), line->out), x = dot(sub(mid, pt(w, "a")), unit(vec(w)));
        if (x < -t * 2 || x > length(vec(w)) + t * 2)
            continue;
        double z = num(find_id(l, text(w, "levelId")), "elevation");
        if (fabs(offset) <= t + 1.5 &&
            (get(o, "returnOf") ||
             (z < fmax(line->ha, line->hb) - 1 && z + wall_top(w, x) > fmin(line->ha, line->hb) + 1))) {
            line->wall = w;
            line->kind = EDGE_WALL;
            line->overhang = 0;
            return;
        }
        if (is(w, "levelId", id(level)) && offset >= -.1 && offset < best && offset < 1200) {
            best = offset;
            line->wall = w;
            line->overhang = fmax(0, offset - t);
        }
    }
    if (!line->wall && line->kind == EDGE_EAVE)
        line->overhang = fmax(0, dot(sub(mid, pt(o, "baseA")), line->out));
}
static V miter_dir(V a, V b) {
    double d = 1 + dot(a, b);
    return d < .05 ? b : mul(add(a, b), 1 / d);
}
static void connect_gutters(RoofLine *edges, int n, double low) {
    int *chain = resize(NULL, sizeof(int) * (size_t)(2 * n + 1));
    bool *used = calloc((size_t)n, sizeof(bool));
    if (!used) {
        free(chain);
        return;
    }
    for (int i = 0; i < n; i++) {
        RoofLine *e = &edges[i];
        e->ma = e->mb = e->out;
        if (fmin(e->ha, e->hb) > low)
            e->gutter = false;
    }
    for (int i = 0; i < n; i++) {
        if (!edges[i].gutter || used[i])
            continue;
        used[i] = true;
        int start = n, end = n;
        chain[start] = i;
        for (int k = 0; k < 2; k++) {
            for (;;) {
                RoofLine cur = edges[chain[k ? start : end]];
                int match = -1;
                for (int j = 0; j < n; j++) {
                    RoofLine c = edges[j];
                    if (!c.gutter || used[j])
                        continue;
                    if ((k ? dist(c.b, cur.a) : dist(c.a, cur.b)) < .5 &&
                        fabs(c.ha + c.hb - cur.ha - cur.hb) < 1) {
                        match = j;
                        break;
                    }
                }
                if (match < 0)
                    break;
                used[match] = true;
                if (k)
                    chain[--start] = match;
                else
                    chain[++end] = match;
            }
        }
        bool closed = end - start >= 2 && dist(edges[chain[start]].a, edges[chain[end]].b) < .5;
        int corners = 0;
        for (int j = start; j <= end; j++) {
            RoofLine *a = edges + chain[j], *b = edges + chain[j == end ? start : j + 1];
            if (j == end && !closed)
                break;
            a->mb = b->ma = miter_dir(a->out, b->out);
            if (cross(a->out, b->out) > .5)
                corners++;
        }
        if (!closed) {
            edges[chain[start]].down_a = edges[chain[end]].down_b = true;
        } else {
            int step = (corners + 3) / 4, index = 0;
            for (int j = start; j <= end; j++) {
                RoofLine *a = edges + chain[j], *b = edges + chain[j == end ? start : j + 1];
                if (cross(a->out, b->out) > .5 && step && index++ % step == 0)
                    a->down_b = true;
            }
        }
    }
    free(chain);
    free(used);
}
int roof_lines(Json *p, Json *level, RoofLine **out) {
    Json *planes = get(p, "roofPlanes"), *s = settings(p);
    int n = 0, cap = 0;
    *out = NULL;
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (!is(o, "levelId", id(level)))
            continue;
        int size = count(get(o, "outline"));
        if (size > 65536 - cap)
            return 0;
        if (size >= 3)
            cap += size;
    }
    if (!cap)
        return 0;
    RoofLine *lines = calloc((size_t)cap, sizeof *lines);
    if (!lines)
        return 0;
    EACH (planes, i) {
        Json *o = at(planes, i), *ring = get(o, "outline");
        if (!is(o, "levelId", id(level)) || count(ring) < 3)
            continue;
        double area = 0;
        EACH (ring, j)
            area += cross(xy(at(ring, j)), xy(at(ring, (j + 1) % count(ring))));
        EACH (ring, j) {
            V a = xy(at(ring, j)), b = xy(at(ring, (j + 1) % count(ring)));
            if (dist(a, b) < .01)
                continue;
            if (area < 0) {
                V swap = a;
                a = b;
                b = swap;
            }
            double h = roof_z(o, a), z = roof_z(o, b);
            lines[n++] = (RoofLine){.a = a,
                                    .b = b,
                                    .out = perp(unit(sub(a, b))),
                                    .ha = h,
                                    .hb = z,
                                    .plane = o,
                                    .span = hypot(dist(a, b), h - z)};
        }
    }
    qsort(lines, (size_t)n, sizeof *lines, roof_line_order);
    int written = 0;
    double lowest = INFINITY;
    for (int i = 0; i < n; i++) {
        RoofLine a = lines[i];
        if (!a.plane)
            continue;
        for (int j = i + 1; j < n; j++) {
            RoofLine b = lines[j];
            if (fmin(b.a.x, b.b.x) > fmax(a.a.x, a.b.x) + .05)
                break;
            if (!b.plane || !partnered(a, b))
                continue;
            a.other = b.plane;
            lines[j].plane = NULL;
            break;
        }
        double rise = -dot(pt(a.plane, "up"), a.out) * num(a.plane, "pitch") * .5;
        bool flat = fabs(a.ha - a.hb) < .25;
        if (a.other) {
            double other = dot(pt(a.other, "up"), a.out) * num(a.other, "pitch") * .5;
            if (rise < -.01 && other < -.01)
                a.kind = flat ? EDGE_RIDGE : EDGE_HIP;
            else if (rise > .01 && other > .01)
                a.kind = EDGE_VALLEY;
            else
                a.kind = EDGE_BREAK;
        } else {
            a.kind = !flat ? EDGE_RAKE : num(a.plane, "pitch") < .01 || rise > .01 ? EDGE_EAVE : EDGE_TOP;
            wall_at_line(p, level, &a);
            if (a.kind != EDGE_WALL && on_another(a, planes))
                a.kind = EDGE_VALLEY;
            if (a.kind == EDGE_EAVE && a.span > .5 && num(a.plane, "pitch") >= 1 && !get(a.plane, "dormerId") &&
                roof_option(s, a.plane, "gutters") &&
                (!get(a.plane, "returnOf") || flag(get(a.plane, "options"), "gutters"))) {
                a.gutter = true;
                lowest = fmin(lowest, fmin(a.ha, a.hb));
            }
        }
        lines[written++] = a;
    }
    if (isfinite(lowest))
        connect_gutters(
            lines, written,
            fmax(lowest + 12, num(level, "elevation") + num(level, "height") + rise_allowance(s) + 24));
    *out = lines;
    return written;
}

double roof_covered(Json *p, int index) {
    Json *levels = get(p, "levels"), *l = at(levels, index), *above = at(levels, index + 1);
    if (flag(settings(p), "roofIgnoreTopFloor") && index + 2 == count(levels))
        above = NULL;
    Boundary *all = calloc(2, sizeof(Boundary));
    if (!all)
        return 0;
    Boundary *out = all + 1;
    double sum = 0;
    if (footprint_borders(p, l, false, all) && footprint_borders(p, above, true, all) && difference(all, out)) {
        for (int i = 0; i < out->n; i++)
            sum += cross(out->edge[i].a, out->edge[i].b);
    }
    free(all);
    return fabs(sum) * .5;
}
