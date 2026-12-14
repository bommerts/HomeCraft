#include "desktop.h"

static V vertex(Json *o, int i) {
    return xy(at(get(o, "pts"), i));
}
static bool open_line(Json *o) {
    return (is(o, "kind", "line") || is(o, "kind", "polyline")) && !flag(o, "closed") &&
           count(get(o, "pts")) >= 2;
}
bool cad_selected(Json *o) {
    return o && here(o) && find_id(get(plan(), "cadShapes"), id(o)) == o;
}
static bool intersect(V a, V u, V b, V w, double *ta, double *tb) {
    double det = cross(u, w);
    if (fabs(det) < 1e-10)
        return false;
    V diff = sub(b, a);
    *ta = cross(diff, w) / det;
    *tb = cross(diff, u) / det;
    return isfinite(*ta) && isfinite(*tb);
}
static int closest_edge(Json *pts, bool close, V p, V *q) {
    double best = 1e30;
    int n = count(pts), edge = -1;
    for (int i = 0; i < (close ? n : n - 1); i++) {
        V a = xy(at(pts, i)), b = xy(at(pts, (i + 1) % n)), hit = closest(p, a, b);
        double dst = dist(p, hit);
        if (dst < best && dist(a, b) > .05) {
            best = dst;
            *q = hit;
            edge = i;
        }
    }
    return edge;
}
static void clear_shape(Json *o) {
    const char *keys[] = {"r",    "rx",     "ry",   "rot",      "rect",       "box",
                          "oval", "closed", "fill", "infinite", "arrowStart", "arrowEnd"};
    for (int i = 0; i < COUNT(keys); i++)
        unset(o, keys[i]);
}
static Json *piece(Json *src, const char *kind, Json *pts, bool first, bool last) {
    Json *o = create(plan(), "cadShapes", text(src, "levelId"));
    const char *keys[] = {"color",        "weight", "dash",       "layer",
                          "construction", "label",  "arrowStart", "arrowEnd"};
    for (int i = 0; i < COUNT(keys); i++) {
        if ((!first && SAME(keys[i], "arrowStart")) || (!last && SAME(keys[i], "arrowEnd")))
            continue;
        if (get(src, keys[i]))
            put(o, keys[i], copy(get(src, keys[i])));
    }
    const char *layer = object_layer(plan(), src, text(src, "layer"));
    if (*layer)
        setstr(o, "layer", layer);
    setstr(o, "kind", kind ? kind : count(pts) == 2 ? "line" : "polyline");
    put(o, "pts", pts);
    return o;
}
static Json *segment_pts(V a, V b) {
    Json *r = node(ARRAY);
    push(r, point(a));
    push(r, point(b));
    return r;
}
static Json *arc_pts(V first, V middle, V last) {
    Json *r = segment_pts(first, middle);
    push(r, point(last));
    return r;
}
static double arc_position(V start, V center, double sweep, V q) {
    V u = sub(start, center), v0 = sub(q, center);
    double a = atan2(cross(u, v0), dot(u, v0));
    if (a * sweep < 0 && fabs(a) > 1e-9)
        a += sweep > 0 ? 2 * PI : -2 * PI;
    return a / sweep;
}
static bool replace_segments(Json *o, int i, bool keep_a, V a, bool keep_b, V b) {
    Json *pts = get(o, "pts"), *one = NULL, *two = NULL;
    if (keep_a) {
        Json *q = node(ARRAY);
        for (int j = 0; j <= i; j++)
            push(q, copy(at(pts, j)));
        if (dist(xy(at(pts, i)), a) > .001)
            push(q, point(a));
        if (count(q) >= 2)
            one = piece(o, NULL, q, true, false);
        else
            drop(q);
    }
    if (keep_b) {
        Json *q = node(ARRAY);
        if (dist(xy(at(pts, i + 1)), b) > .001)
            push(q, point(b));
        for (int j = i + 1; j < count(pts); j++)
            push(q, copy(at(pts, j)));
        if (count(q) >= 2)
            two = piece(o, NULL, q, false, true);
        else
            drop(q);
    }
    if (!one && !two)
        return false;
    select_one(one ? one : two);
    if (one && two)
        toggle_selection(two);
    erase(plan(), o);
    return true;
}
bool cad_split(Json *o, V q) {
    Json *pts = get(o, "pts");
    int n = count(pts);
    if (!n)
        return false;
    V a = vertex(o, 0);
    if (is(o, "kind", "circle")) {
        double r = num(o, "r");
        if (r <= .05 || dist(q, a) < 1e-8)
            return false;
        V u = mul(unit(sub(q, a)), r);
        clear_shape(o);
        setstr(o, "kind", "arc");
        put(o, "pts", arc_pts(add(a, rotate(u, .001)), sub(a, u), add(a, rotate(u, -.001))));
        select_one(o);
        return true;
    }
    if (is(o, "kind", "arc") && n == 3) {
        V c, b = vertex(o, 2);
        double sweep;
        if (!arc_geometry(a, vertex(o, 1), b, &c, &sweep) || dist(q, c) < 1e-6)
            return false;
        double t = arc_position(a, c, sweep, q);
        V radial = sub(a, c), x = add(c, rotate(radial, t * sweep));
        if (t <= 0 || t >= 1 || dist(x, a) < .05 || dist(x, b) < .05)
            return false;
        Json *one = piece(o, "arc", arc_pts(a, add(c, rotate(radial, t * sweep * .5)), x), true, false);
        Json *two = piece(o, "arc", arc_pts(x, add(c, rotate(radial, (1 + t) * sweep * .5)), b), false, true);
        select_one(one);
        toggle_selection(two);
        erase(plan(), o);
        return true;
    }
    if (!is(o, "kind", "line") && !is(o, "kind", "polyline"))
        return false;
    bool closed = flag(o, "closed");
    V split0;
    int k = closest_edge(pts, closed, q, &split0);
    if (k < 0)
        return false;
    if (is(o, "kind", "line")) {
        double fraction = dist(a, split0) / dist(a, vertex(o, 1));
        if (fraction < .01 || fraction > .99)
            return false;
    }
    if (closed) {
        Json *ring = node(ARRAY);
        push(ring, point(split0));
        for (int j = 1; j <= n; j++) {
            V v0 = xy(at(pts, (k + j) % n));
            if (dist(v0, split0) > .001)
                push(ring, point(v0));
        }
        push(ring, point(split0));
        clear_shape(o);
        put(o, "pts", ring);
        select_one(o);
        return true;
    }
    if ((k == 0 && dist(split0, a) < .05) || (k == n - 2 && dist(split0, vertex(o, n - 1)) < .05))
        return false;
    return replace_segments(o, k, true, split0, true, split0);
}
static V keep_end(Json *line, V x, V click) {
    V a = vertex(line, 0), b = vertex(line, 1), d = unit(sub(b, a));
    double p = dot(sub(a, x), d), q = dot(sub(b, x), d), side = dot(sub(click, x), d);
    if (fabs(side) < 1e-6 || p * q >= 0)
        return fabs(p) >= fabs(q) ? a : b;
    return p * side > 0 ? a : b;
}
static bool same_pen(Json *a, Json *b) {
    return SAME(text(a, "color"), text(b, "color")) && SAME(text(a, "dash"), text(b, "dash")) &&
           SAME(object_layer(plan(), a, text(a, "layer")), object_layer(plan(), b, text(b, "layer"))) &&
           number(a, "weight", 1) == number(b, "weight", 1) &&
           flag(a, "construction") == flag(b, "construction");
}
bool cad_edit(Json *a, V pick_a, Json *b, V pick_b, int op, double amount) {
    if (!a || !b || a == b || !open_line(a) || !open_line(b) || count(get(a, "pts")) != 2 ||
        count(get(b, "pts")) != 2 || amount < 0)
        return false;
    V p = vertex(a, 0), q = vertex(b, 0), u = sub(vertex(a, 1), p), v0 = sub(vertex(b, 1), q);
    double t, s;
    if (!intersect(p, u, q, v0, &t, &s))
        return false;
    V x = add(p, mul(u, t)), k1 = keep_end(a, x, pick_a), k2 = keep_end(b, x, pick_b);
    if (dist(k1, x) <= .05 || dist(k2, x) <= .05)
        return false;
    V d1 = unit(sub(k1, x)), d2 = unit(sub(k2, x));
    double theta = acos(clamp(dot(d1, d2), -1, 1));
    if (theta < 1e-6 || theta > PI - 1e-6)
        return false;
    double cut = op == CAD_JOIN ? 0 : op == CAD_FILLET ? amount / tan(theta * .5) : amount;
    if (cut > dist(k1, x) - .05 || cut > dist(k2, x) - .05)
        return false;
    V l = add(x, mul(d1, cut)), r = add(x, mul(d2, cut));
    bool curved = op == CAD_FILLET && cut > 1e-6;
    if (same_pen(a, b) && !curved) {
        Json *points = segment_pts(k1, l);
        if (cut > 1e-6)
            push(points, point(r));
        push(points, point(k2));
        select_one(piece(a, "polyline", points, false, false));
    } else {
        select_one(piece(a, "line", segment_pts(k1, l), false, false));
        if (curved) {
            V mid = add(x, mul(unit(add(d1, d2)), amount / sin(theta * .5) - amount));
            toggle_selection(piece(a, "arc", arc_pts(l, mid, r), false, false));
        } else if (cut > 1e-6)
            toggle_selection(piece(a, "line", segment_pts(l, r), false, false));
        toggle_selection(piece(b, "line", segment_pts(k2, r), false, false));
    }
    erase(plan(), a);
    erase(plan(), b);
    return true;
}
/* Analytic intersections keep the trim ends of curved boundaries on the curve. */
int cad_line_hits(Json *boundary, V a, V b, bool ray, V *hits, int cap) {
    int count0 = 0;
    V u = sub(b, a);
    double len = length(u);
    if (len < 1e-9 || cap <= 0)
        return 0;
    bool arc = is(boundary, "kind", "arc"),
         ellipse = is(boundary, "kind", "ellipse") && !flag(boundary, "oval");
    V center = vertex(boundary, 0), start = center;
    double sweep = 0;
    if ((arc && arc_geometry(start, vertex(boundary, 1), vertex(boundary, 2), &center, &sweep)) || ellipse ||
        is(boundary, "kind", "circle")) {
        double rx = arc ? dist(start, center) : number(boundary, "rx", num(boundary, "r")),
               ry = number(boundary, "ry", rx);
        if (rx <= 1e-12 || ry <= 1e-12)
            return 0;
        V x = rotate(sub(a, center), -num(boundary, "rot")), d = rotate(u, -num(boundary, "rot"));
        x = v(x.x / rx, x.y / ry);
        d = v(d.x / rx, d.y / ry);
        double A = dot(d, d), B = dot(x, d), C = dot(x, x) - 1, disc = B * B - A * C;
        if (disc < -1e-10 || A <= 0)
            return 0;
        for (int i = -1; i <= 1 && count0 < cap; i += 2) {
            double t = (-B + i * sqrt(fmax(0, disc))) / A;
            if (t >= -1e-8 && (ray || t <= 1 + 1e-8)) {
                V hit = add(a, mul(u, t));
                double at0 = arc ? arc_position(start, center, sweep, hit) : 0;
                if (at0 >= -1e-7 && at0 <= 1 + 1e-7)
                    hits[count0++] = hit;
            }
            if (disc <= 1e-12)
                break;
        }
        return count0;
    }
    CadPath p = cad_path(boundary, 96);
    for (int i = p.closed ? 0 : 1; i < p.n && count0 < cap; i++) {
        V c = p.p[(i + p.n - 1) % p.n];
        double t, s;
        if (intersect(a, u, c, sub(p.p[i], c), &t, &s) && t >= -1e-8 && (ray || t <= 1 + 1e-8) &&
            ((s >= -1e-8 && s <= 1 + 1e-8) || flag(boundary, "infinite")))
            hits[count0++] = add(a, mul(u, t));
    }
    free(p.p);
    return count0;
}
bool cad_trim(Json *o, V pick0, Json *boundaries, bool extend) {
    if (!open_line(o) || !count(boundaries))
        return false;
    Json *pts = get(o, "pts");
    int n = count(pts);
    bool last = dist(pick0, vertex(o, n - 1)) <= dist(pick0, vertex(o, 0));
    V q = {0};
    int k = extend ? (last ? n - 2 : 0) : closest_edge(pts, false, pick0, &q);
    if (k < 0)
        return false;
    V a = vertex(o, k), b = vertex(o, k + 1);
    if (extend && !last) {
        V tmp = a;
        a = b;
        b = tmp;
    }
    V u = sub(b, a);
    double len2 = dot(u, u);
    if (len2 < 1e-8)
        return false;
    double tp = dot(sub(pick0, a), u) / len2, lo = 0, hi = extend ? 1e30 : 1;
    EACH (boundaries, i) {
        Json *bound = at(boundaries, i);
        if (!get(bound, "pts"))
            bound = find_id(get(plan(), "cadShapes"), id(bound));
        if (!bound)
            continue;
        if (bound == o || (*id(o) && SAME(id(o), id(bound))))
            continue;
        int cap = (int)clamp(count(get(bound, "pts")) * 12., 128, 65536);
        V *hits = resize(NULL, (size_t)cap * sizeof(V));
        int m = cad_line_hits(bound, a, b, extend, hits, cap);
        for (int j = 0; j < m; j++) {
            double t = dot(sub(hits[j], a), u) / len2;
            if (extend) {
                if (t > 1 + 1e-6 && t < hi)
                    hi = t;
            } else if (t > 1e-6 && t < 1 - 1e-6) {
                if (t <= tp)
                    lo = fmax(lo, t);
                else
                    hi = fmin(hi, t);
            }
        }
        free(hits);
    }
    if (extend) {
        if (hi > 1e29)
            return false;
        setxy(at(pts, last ? n - 1 : 0), add(a, mul(u, hi)));
        return true;
    }
    if (!lo && hi == 1)
        return false;
    return replace_segments(o, k, lo > 0, add(a, mul(u, lo)), hi < 1, add(a, mul(u, hi)));
}

static Json *offset_copy(Json *o, double amount) {
    Json *points = get(o, "pts");
    int n = count(points);
    if (!n || fabs(amount) < 1e-6 || !isfinite(amount))
        return NULL;
    Json *new_pts = NULL;
    if (is(o, "kind", "line") || is(o, "kind", "polyline")) {
        bool closed = flag(o, "closed");
        if (n < 2)
            return NULL;
        if (closed && polygon_signed_area(points) > 0)
            amount = -amount;
        new_pts = node(ARRAY);
        for (int i = 0; i < n; i++) {
            V p = vertex(o, i), u = unit(sub(p, vertex(o, (i + n - 1) % n))),
              w = unit(sub(vertex(o, (i + 1) % n), p));
            V x = add(p, mul(perp(u), amount)), y = add(p, mul(perp(w), amount));
            V result = y;
            double t, s;
            if (!closed && i == n - 1)
                result = x;
            else if ((closed || i) && intersect(x, u, y, w, &t, &s)) {
                if (fabs(t) > 1e6) {
                    drop(new_pts);
                    return NULL;
                }
                result = add(x, mul(u, t));
            }
            push(new_pts, point(result));
        }
        if (closed) {
            double before = polygon_signed_area(points), after = polygon_signed_area(new_pts);
            if (before * after <= 0) {
                drop(new_pts);
                return NULL;
            }
            for (int j = 0; j < n; j++) {
                V old = sub(vertex(o, (j + 1) % n), vertex(o, j)),
                  new0 = sub(xy(at(new_pts, (j + 1) % n)), xy(at(new_pts, j)));
                if (dot(old, new0) <= 0) {
                    drop(new_pts);
                    return NULL;
                }
            }
        }
    } else if (is(o, "kind", "arc")) {
        V c;
        double sweep;
        if (!arc_geometry(vertex(o, 0), vertex(o, 1), vertex(o, 2), &c, &sweep))
            return NULL;
        double r = dist(c, vertex(o, 0)) + amount;
        if (r < .1)
            return NULL;
        new_pts = node(ARRAY);
        for (int i = 0; i < 3; i++)
            push(new_pts, point(add(c, mul(unit(sub(vertex(o, i), c)), r))));
    } else if (is(o, "kind", "circle")) {
        if (num(o, "r") + amount < .1)
            return NULL;
    } else if (is(o, "kind", "ellipse")) {
        if (fmin(num(o, "rx"), num(o, "ry")) + amount < .1)
            return NULL;
    } else
        return NULL;
    Json *r = node(OBJECT);
    EACH (o, i)
        if (!SAME(at(o, i)->key, "id"))
            put(r, at(o, i)->key, copy(at(o, i)));
    if (new_pts)
        put(r, "pts", new_pts);
    else if (is(o, "kind", "circle"))
        setnum(r, "r", num(o, "r") + amount);
    else {
        setnum(r, "rx", num(o, "rx") + amount);
        setnum(r, "ry", num(o, "ry") + amount);
    }
    const char *layer = object_layer(plan(), o, text(o, "layer"));
    if (*layer)
        setstr(r, "layer", layer);
    return r;
}
/* Keep direction changes, including retraced edges. A distance-only test
   can remove real corners from short segments and retain straight long ones. */
static void simplify(Json *o, bool duplicates) {
    Json *pts = get(o, "pts");
    bool closed = flag(o, "closed");
    int n = count(pts), minimum = closed ? 3 : 2;
    if (n <= minimum)
        return;
    int *kept = resize(NULL, (size_t)n * sizeof *kept);
    int m = 0;
    for (int i = 0; i < n; i++)
        if (!duplicates || !i || dist(vertex(o, i), vertex(o, i - 1)) > .05)
            kept[m++] = i;
    if (duplicates && closed && m > minimum && dist(vertex(o, kept[0]), vertex(o, kept[m - 1])) <= .05)
        m--;
    int left = 0;
    if (m >= minimum) {
        V first = vertex(o, kept[0]), prev = vertex(o, kept[m - 1]);
        for (int i = 0; i < m; i++) {
            V p = vertex(o, kept[i]), next = i + 1 == m ? first : vertex(o, kept[i + 1]);
            V u = unit(sub(p, prev)), v0 = unit(sub(next, p));
            if ((!closed && (!i || i + 1 == m)) || fabs(cross(u, v0)) >= 1e-6 || dot(u, v0) <= 0)
                kept[left++] = kept[i];
            prev = p;
        }
    }
    if (left >= minimum && left < n) {
        int to = 0;
        for (int i = 0; i < n; i++) {
            if (to < left && kept[to] == i)
                pts->child[to++] = pts->child[i];
            else
                drop(pts->child[i]);
        }
        pts->n = left;
    }
    free(kept);
}
typedef struct {
    Json *pts;
    V start, end;
    bool used;
} JoinPart;
Json *cad_join_selection(void) {
    int n = selection_count();
    if (n < 2 || !open_line(app.sel) || !cad_selected(app.sel) || item_locked(app.sel))
        return NULL;
    JoinPart *parts = resize(NULL, (size_t)n * sizeof *parts);
    int *order = resize(NULL, (size_t)(2 * n - 1) * sizeof *order);
    for (int i = 0; i < n; i++) {
        Json *o = selected_at(i), *pts = get(o, "pts");
        parts[i] = (JoinPart){0};
        if (cad_selected(o) && open_line(o) && !item_locked(o))
            parts[i] = (JoinPart){pts, vertex(o, 0), vertex(o, count(pts) - 1), !i};
    }
    /* Negative indices represent reversed segments. Only copy vertices once,
       even when all of the matching segments belong at the start of the chain. */
    int head = n - 1, tail = n, total = count(parts[0].pts);
    order[head] = 1;
    V a = parts[0].start, b = parts[0].end;
    for (;;) {
        int before = tail - head;
        for (int j = 1; j < n; j++) {
            JoinPart *part = parts + j;
            int len = count(part->pts);
            if (part->used || !len || len - 1 > 65536 - total)
                continue;
            if (dist(part->start, b) <= .5) {
                order[tail++] = j + 1;
                b = part->end;
            } else if (dist(part->end, b) <= .5) {
                order[tail++] = -(j + 1);
                b = part->start;
            } else if (dist(part->end, a) <= .5) {
                order[--head] = j + 1;
                a = part->start;
            } else if (dist(part->start, a) <= .5) {
                order[--head] = -(j + 1);
                a = part->end;
            } else
                continue;
            part->used = true;
            total += len - 1;
        }
        if (tail - head == before)
            break;
    }
    Json *out = NULL;
    if (tail - head > 1) {
        Json *chain = node(ARRAY);
        for (int i = head; i < tail; i++) {
            Json *pts = parts[abs(order[i]) - 1].pts;
            for (int k = i == head ? 0 : 1; k < count(pts); k++)
                push(chain, copy(at(pts, order[i] < 0 ? count(pts) - 1 - k : k)));
        }
        bool closed = total > 3 && dist(a, b) < .5;
        if (closed)
            remove_at(chain, count(chain) - 1);
        out = piece(app.sel, "polyline", chain, false, false);
        if (closed)
            setbool(out, "closed", true);
        simplify(out, false);
        for (int i = n - 1; i >= 0; i--)
            if (parts[i].used)
                erase(plan(), selected_at(i));
        select_one(out);
    }
    free(parts);
    free(order);
    return out;
}
Json *cad_offset(Json *o, double amount) {
    Json *r = offset_copy(o, amount);
    if (!r)
        return NULL;
    assign_entity_id(r, "cadShapes");
    return push(get(plan(), "cadShapes"), r);
}
static CadPath conversion_path(Json *o, int detail) {
    if (detail < 3 || (!is(o, "kind", "arc") && !is(o, "kind", "circle") && !is(o, "kind", "ellipse")))
        return cad_path(o, detail);
    int segments = detail > 1024 ? 1024 : detail;
    if (is(o, "kind", "arc")) {
        V a = vertex(o, 0), center;
        double sweep;
        if (!arc_geometry(a, vertex(o, 1), vertex(o, 2), &center, &sweep))
            return (CadPath){0};
        CadPath out = {.n = segments + 1};
        out.p = resize(NULL, (size_t)out.n * sizeof *out.p);
        for (int i = 0; i < out.n; i++)
            out.p[i] = add(center, rotate(sub(a, center), sweep * i / segments));
        out.p[0] = a;
        out.p[segments] = vertex(o, 2);
        return out;
    }
    if (flag(o, "oval")) {
        CadPath outline = cad_path(o, 1024);
        if (outline.n < 3)
            return outline;
        double length0 = 0;
        for (int i = 0; i < outline.n; i++)
            length0 += dist(outline.p[i], outline.p[(i + 1) % outline.n]);
        CadPath out = {.n = segments, .closed = true};
        out.p = resize(NULL, (size_t)out.n * sizeof *out.p);
        double start = 0;
        int edge = 0;
        for (int i = 0; i < out.n; i++) {
            double t = length0 * i / segments;
            V a, b;
            double len;
            for (;;) {
                a = outline.p[edge];
                b = outline.p[(edge + 1) % outline.n];
                len = dist(a, b);
                if (start + len >= t || edge == outline.n - 1)
                    break;
                start += len;
                edge++;
            }
            out.p[i] = add(a, mul(sub(b, a), clamp((t - start) / fmax(1e-10, len), 0, 1)));
        }
        free(outline.p);
        return out;
    }
    if (segments == 3) {
        CadPath out = cad_path(o, 6);
        if (out.n == 6) {
            out.n = 3;
            out.p[1] = out.p[2];
            out.p[2] = out.p[4];
        }
        return out;
    }
    return cad_path(o, segments);
}
bool cad_convert(Json *o, const char *target, int detail) {
    Json *pts = get(o, "pts");
    if (!o || !count(pts) || item_locked(o))
        return false;
    if (SAME(target, "flip")) {
        V a = vertex(o, 0), b = vertex(o, count(pts) - 1);
        if (is(o, "kind", "line")) {
            V mid = sub(mul(add(a, b), .5), mul(perp(sub(b, a)), .2));
            mid = v(floor(mid.x * 1000 + .5) / 1000, floor(mid.y * 1000 + .5) / 1000);
            setstr(o, "kind", "arc");
            put(o, "pts", arc_pts(a, mid, b));
        } else if (is(o, "kind", "arc")) {
            setstr(o, "kind", "line");
            put(o, "pts", segment_pts(a, b));
        } else
            return false;
    } else if (SAME(target, "close")) {
        if (count(pts) < 3 || (!is(o, "kind", "polyline") && !is(o, "kind", "spline")))
            return false;
        if (flag(o, "closed")) {
            unset(o, "closed");
            unset(o, "rect");
            unset(o, "box");
            unset(o, "fill");
        } else
            setbool(o, "closed", true);
    } else if (SAME(target, "simplify") && is(o, "kind", "polyline"))
        simplify(o, true);
    else if (SAME(target, "spline") && is(o, "kind", "polyline") && count(pts) > 2) {
        unset(o, "rect");
        unset(o, "box");
        setstr(o, "kind", "spline");
    } else if (SAME(target, "unspline") && is(o, "kind", "spline"))
        setstr(o, "kind", "polyline");
    else if ((SAME(target, "construction") || SAME(target, "line")) && is(o, "kind", "line")) {
        bool guide = SAME(target, "construction");
        setbool(o, "construction", guide);
        unset(o, "infinite");
        setstr(o, "layer", guide ? "cad-construction" : "cad");
    } else if (SAME(target, "polyline") || SAME(target, "cloud") || SAME(target, "segments")) {
        CadPath path0 = conversion_path(o, detail);
        bool cloud = SAME(target, "cloud"), split = SAME(target, "segments");
        if (path0.n < 2 || (cloud && !path0.closed) || (split && path0.n > 4096)) {
            free(path0.p);
            return false;
        }
        if (split) {
            select_one(NULL);
            for (int i = path0.closed ? 0 : 1; i < path0.n; i++) {
                V a = path0.p[(i + path0.n - 1) % path0.n], b = path0.p[i];
                if (dist(a, b) > .05)
                    toggle_selection(piece(o, "line", segment_pts(a, b), i == 1, i == path0.n - 1));
            }
            free(path0.p);
            if (!selection_count())
                return false;
            erase(plan(), o);
            return true;
        }
        Json *points = node(ARRAY);
        for (int i = 0; i < path0.n; i++)
            push(points, point(path0.p[i]));
        free(path0.p);
        if (cloud) {
            Json *mark = create(plan(), "annotations", text(o, "levelId"));
            setstr(mark, "kind", "cloud");
            setnum(mark, "arc", 15);
            put(mark, "pts", points);
            select_one(mark);
            erase(plan(), o);
            return true;
        }
        unset(o, "r");
        unset(o, "rx");
        unset(o, "ry");
        unset(o, "rot");
        unset(o, "oval");
        setstr(o, "kind", "polyline");
        put(o, "pts", points);
        if (path0.closed)
            setbool(o, "closed", true);
    } else
        return false;
    return true;
}
static bool in_box(V p, V a, V b) {
    return p.x >= fmin(a.x, b.x) - 1e-6 && p.x <= fmax(a.x, b.x) + 1e-6 && p.y >= fmin(a.y, b.y) - 1e-6 &&
           p.y <= fmax(a.y, b.y) + 1e-6;
}
static bool stretchable(Json *o, V a, V b) {
    if (!here(o))
        return false;
    Json *pts = get(o, "pts");
    bool included = !count(pts) && get(o, "at") && in_box(pt(o, "at"), a, b);
    EACH (pts, i)
        if (in_box(xy(at(pts, i)), a, b)) {
            included = true;
            break;
        }
    if (!included)
        return false;
    const char *layer = object_layer(plan(), o, default_layer(o));
    return visible(plan(), layer, false) && !layer_locked(layer);
}
static V shifted(V p, V delta) {
    V q = add(p, delta);
    return v(floor(q.x * 1000 + .5) * .001, floor(q.y * 1000 + .5) * .001);
}
static void stretch_body(Json *o, V a, V b, V delta) {
    Json *pts = get(o, "pts");
    if (!count(pts)) {
        V tip = pt(o, "tip");
        translate_body(o, sub(shifted(pt(o, "at"), delta), pt(o, "at")));
        if (is(o, "kind", "label") && get(o, "tip"))
            setpt(o, "tip", tip);
        return;
    }
    int moved = 0;
    EACH (pts, i) {
        V p = xy(at(pts, i));
        if (in_box(p, a, b)) {
            setxy(at(pts, i), shifted(p, delta));
            moved++;
        }
    }
    if (moved < count(pts) && (flag(o, "box") || flag(o, "rect"))) {
        V u = sub(vertex(o, 1), vertex(o, 0)), w = sub(vertex(o, 3), vertex(o, 0));
        if (count(pts) != 4 || length(u) < .05 || length(w) < .05 || fabs(dot(unit(u), unit(w))) > .0001 ||
            dist(vertex(o, 2), add(vertex(o, 1), w)) > .002) {
            unset(o, "rect");
            unset(o, "box");
        }
    }
}
bool cad_stretch(V a, V b, V delta) {
    if (length(delta) < .0005)
        return false;
    const char *groups[] = {"cadShapes", "annotations", "cadBlocks"};
    bool ok = false;
    for (int k = 0; k < COUNT(groups); k++) {
        Json *items = get(plan(), groups[k]);
        EACH (items, i) {
            Json *o = at(items, i);
            if (!stretchable(o, a, b))
                continue;
            stretch_body(o, a, b, delta);
            ok = true;
        }
    }
    return ok;
}
Json *cad_stretch_preview(Json *o) {
    if (app.variant != CAD_STRETCH || app.drag != DRAG_CAD || app.printing || !get(app.tool_options, "a"))
        return NULL;
    V a = pt(app.tool_options, "a"), b = pt(app.tool_options, "b");
    if (!stretchable(o, a, b))
        return NULL;
    Json *preview = copy(o);
    stretch_body(preview, a, b, sub(app.end, app.start));
    return preview;
}
void cad_stretch_start(V q) {
    Json *ops = app.tool_options;
    if (!get(ops, "a") || !in_box(q, pt(ops, "a"), pt(ops, "b"))) {
        unset(ops, "a");
        unset(ops, "b");
    }
}
void cad_stretch_release(V start, V end) {
    Json *ops = app.tool_options;
    if (!get(ops, "a")) {
        if (fabs(start.x - end.x) >= 1 && fabs(start.y - end.y) >= 1) {
            setpt(ops, "a", start);
            setpt(ops, "b", end);
        }
        return;
    }
    V a = pt(ops, "a"), b = pt(ops, "b"), delta = sub(end, start);
    if (cad_stretch(a, b, delta)) {
        setpt(ops, "a", add(a, delta));
        setpt(ops, "b", add(b, delta));
        changed(true);
    }
}

bool cad_picking(void) {
    int cmd = app.variant;
    return cmd == CAD_PICK || cmd == CAD_BREAK || cmd == CAD_JOIN || cmd == CAD_FILLET || cmd == CAD_CHAMFER ||
           cmd == CAD_TRIM || cmd == CAD_EXTEND;
}
void cad_edit_motion(V p, WPARAM keys) {
    app.snap_active = false;
    if (app.variant == CAD_BREAK)
        snap_position(p, false, (keys & MK_CONTROL) || keydown(VK_CONTROL), keydown('S'), false);
    else {
        Json *hit = cad_target(p);
        if (hit)
            setstr(app.tool_options, "hover", id(hit));
        else
            unset(app.tool_options, "hover");
    }
    redraw();
}
static void restore_boundaries(Json *ids) {
    Json *shapes = get(plan(), "cadShapes");
    select_one(NULL);
    EACH (ids, i) {
        Json *target = find_id(shapes, id(at(ids, i)));
        if (cad_selected(target) && !item_locked(target))
            toggle_selection(target);
    }
}
bool cad_edit_click(V p) {
    int cmd = app.variant;
    if (!cad_picking())
        return false;
    Json *ops = app.tool_options, *o = cad_target(p), *shapes = get(plan(), "cadShapes");
    if (cmd == CAD_PICK) {
        select_one(o);
        set_tool(SELECT_TOOL);
        return true;
    }
    bool ok = false;
    if (cmd == CAD_BREAK) {
        Json *src = find_id(shapes, text(ops, "target"));
        if (!src)
            src = o;
        if (src && !item_locked(src))
            ok = cad_split(src, snap_position(p, false, keydown(VK_CONTROL), keydown('S'), false));
    } else if (cmd == CAD_TRIM || cmd == CAD_EXTEND) {
        Json *boundaries = get(ops, "boundaries");
        if (!count(boundaries) && o) {
            setstr(push(ensure(ops, "boundaries", ARRAY), node(OBJECT)), "id", id(o));
            select_one(o);
            redraw();
            return true;
        }
        if (!o)
            return true;
        if (cad_trim(o, p, boundaries, cmd == CAD_EXTEND)) {
            restore_boundaries(boundaries);
            unset(ops, "hover");
            changed(true);
            return true;
        }
    } else if (o) {
        Json *first = find_id(shapes, text(ops, "first"));
        if (!first) {
            if (!open_line(o) || count(get(o, "pts")) != 2) {
                notice(L"Choose a straight CAD line.");
                return true;
            }
            setstr(ops, "first", id(o));
            setpt(ops, "pick", p);
            select_one(o);
            redraw();
            return true;
        }
        Json *cfg = get(settings(plan()), "cadDefaults");
        double amount = cmd == CAD_CHAMFER ? number(cfg, "chamfer", 6) : number(cfg, "filletRadius", 12);
        ok = cad_edit(first, pt(ops, "pick"), o, p, cmd, amount);
    }
    if (!ok) {
        notice(cmd == CAD_BREAK ? L"Click between the endpoints of a CAD line, arc, circle or polyline."
               : cmd == CAD_TRIM || cmd == CAD_EXTEND
                   ? L"Select a line or open polyline that can meet the cutting boundary."
                   : L"Choose two intersecting line directions with enough room for the corner.");
        return true;
    }
    set_tool(SELECT_TOOL);
    changed(true);
    return true;
}
static void set_radius(void) {
    const Setting f[] = {{L"Corner", "filletRadius", L"Fillet radius", DISTANCE, 12, 0, 12000},
                         {L"Corner", "chamfer", L"Chamfer distance", DISTANCE, 6, 0, 12000}};
    Json *cfg = get(settings(plan()), "cadDefaults"), *draft = cfg ? copy(cfg) : node(OBJECT);
    Inspector ui = {L"Fillet and Chamfer", draft, f, COUNT(f)};
    if (inspect_settings(&ui)) {
        put(settings(plan()), "cadDefaults", copy(draft));
        changed(true);
    }
    drop(draft);
}
typedef struct {
    Inspector *ui;
    Json *copies;
    double distance;
    int side;
    char count[80];
} OffsetEdit;
static void offset_changed(HWND h, Json *edits, void *context) {
    OffsetEdit *state = context;
    int side = is(edits, "side", "both") ? 2 : is(edits, "side", "in") ? -1 : 1;
    double distance = number(edits, "distance", state->ui->fields[0].initial);
    if (state->copies && distance == state->distance && side == state->side)
        return;
    state->distance = distance;
    state->side = side;
    drop(state->copies);
    state->copies = node(ARRAY);
    state->ui->validation_error = NULL;
    if (side == 2 && selection_count() > 2048)
        state->ui->validation_error = L"Select up to 2,048 shapes for a two-sided offset.";
    for (int i = 0; i < selection_count() && !state->ui->validation_error; i++) {
        Json *o = selected_at(i);
        if (!cad_selected(o)) {
            state->ui->validation_error = L"Select CAD lines, polylines, arcs, circles or ellipses.";
            break;
        }
        for (int k = 0; k < (side == 2 ? 2 : 1); k++) {
            Json *r = offset_copy(o, side < 0 || k ? -distance : distance);
            if (!r) {
                state->ui->validation_error =
                    L"Cannot offset every selected shape. Choose a smaller distance or a different side.";
                break;
            }
            push(state->copies, r);
        }
    }
    if (state->ui->validation_error)
        strcpy(state->count, "No copies");
    else
        snprintf(state->count, sizeof state->count,
                 count(state->copies) == 1 ? "%d selected, %d copy" : "%d selected, %d copies",
                 selection_count(), count(state->copies));
    refresh_inspector_field(h, "_count");
}
static void make_offset(void) {
    Json *opts = node(OBJECT), *cfg = get(settings(plan()), "cadDefaults");
    OffsetEdit state = {0};
    const Setting f[] = {
        {L"Offset", "distance", L"Distance", POSITIVE, number(cfg, "offset", 12), .1, 100000},
        {L"Offset", "side", L"Side", CHOICE, 0, 0, 0, "out=Outside or left|in=Inside or right|both=Both sides"},
        {L"Offset", "_count", L"Result", READ_FIELD, 0, 0, 0, state.count}};
    Inspector ui = {L"Offset", opts, f, COUNT(f), .on_edit = offset_changed, .context = &state};
    state.ui = &ui;
    if (inspect_settings(&ui) && count(state.copies)) {
        setnum(ensure(settings(plan()), "cadDefaults", OBJECT), "offset", state.distance);
        select_one(NULL);
        Json *list = get(plan(), "cadShapes");
        EACH (state.copies, i) {
            Json *o = at(state.copies, i);
            assign_entity_id(o, "cadShapes");
            push(list, o);
            toggle_selection(o);
        }
        state.copies->n = 0;
        changed(true);
    }
    drop(state.copies);
    drop(opts);
}
static bool convert_dialog(Json *o) {
    Json *rows = node(ARRAY);
    if (!is(o, "kind", "polyline"))
        setstr(list_row(rows, "Polyline", NULL), "id", "polyline");
    if (is(o, "kind", "polyline") && count(get(o, "pts")) > 2)
        setstr(list_row(rows, "Spline", NULL), "id", "spline");
    if (is(o, "kind", "spline"))
        setstr(list_row(rows, "Polyline through control points", NULL), "id", "unspline");
    if (is(o, "kind", "line"))
        setstr(list_row(rows, flag(o, "construction") ? "Plain line" : "Construction line", NULL), "id",
               flag(o, "construction") ? "line" : "construction");
    if (is(o, "kind", "circle") || is(o, "kind", "ellipse") || flag(o, "closed"))
        setstr(list_row(rows, "Revision cloud", NULL), "id", "cloud");
    setstr(list_row(rows, "Separate line segments", NULL), "id", "segments");
    bool curve = is(o, "kind", "arc") || is(o, "kind", "circle") || is(o, "kind", "ellipse");
    Json *draft = node(OBJECT);
    setstr(draft, "target", id(at(rows, 0)));
    const Setting f[] = {{L"Polyline", "target", L"Convert to", CHOICE, 0, 0, 0, NULL, rows},
                         {L"Polyline", "sides",
                          is(o, "kind", "arc") ? L"Number of segments" : L"Number of sides", INTEGER, 24, 3,
                          1024}};
    Inspector ui = {L"Convert Polyline", draft, f, curve ? 2 : 1};
    bool ok = false;
    if (inspect_settings(&ui)) {
        ok = cad_convert(o, text(draft, "target"), curve ? (int)number(draft, "sides", 24) : 96);
        if (!ok)
            notice(L"This shape cannot be converted. Check the shape and the requested number of segments.");
    }
    drop(draft);
    drop(rows);
    return ok;
}
bool cad_edit_command(int cmd) {
    if (cmd == CAD_SET_RADIUS) {
        set_radius();
        return true;
    }
    if (cmd == CAD_STRETCH) {
        start_variant(RECT_TOOL, cmd, node(OBJECT));
        return true;
    }
    if (cmd == CAD_PICK || cmd == CAD_BREAK || cmd == CAD_TRIM || cmd == CAD_EXTEND || cmd == CAD_JOIN ||
        cmd == CAD_FILLET || cmd == CAD_CHAMFER) {
        Json *opts = node(OBJECT);
        if (cmd == CAD_BREAK && cad_selected(app.sel))
            setstr(opts, "target", id(app.sel));
        if ((cmd == CAD_JOIN || cmd == CAD_FILLET || cmd == CAD_CHAMFER) && cad_selected(app.sel) &&
            open_line(app.sel) && count(get(app.sel, "pts")) == 2) {
            V a = vertex(app.sel, 0), b = vertex(app.sel, 1);
            V q = app.have_click && dist(closest(app.last_click, a, b), app.last_click) * tool_zoom() < 12
                      ? app.last_click
                      : mul(add(a, b), .5);
            setstr(opts, "first", id(app.sel));
            setpt(opts, "pick", q);
        }
        if (cmd == CAD_TRIM || cmd == CAD_EXTEND) {
            Json *a = put(opts, "boundaries", node(ARRAY));
            for (int i = 0; i < selection_count(); i++)
                if (cad_selected(selected_at(i)))
                    setstr(push(a, node(OBJECT)), "id", id(selected_at(i)));
        }
        start_variant(SELECT_TOOL, cmd, opts);
        return true;
    }
    if (cmd != CAD_LINE_ARC && cmd != CAD_CLOSE && cmd != CAD_SIMPLIFY && cmd != CAD_CONVERT &&
        cmd != CAD_OFFSET && cmd != CAD_JOIN_CHAINS && cmd != CAD_SPLIT_LINES)
        return false;
    if (!cad_selected(app.sel)) {
        notice(L"Select a CAD object first.");
        return true;
    }
    for (int i = 0; i < selection_count(); i++)
        if (item_locked(selected_at(i)))
            return true;
    if (cmd == CAD_OFFSET) {
        make_offset();
        return true;
    }
    if (cmd == CAD_CONVERT) {
        if (convert_dialog(app.sel))
            changed(true);
        return true;
    }
    bool ok = false;
    if (cmd == CAD_JOIN_CHAINS)
        ok = cad_join_selection() != NULL;
    else if (cmd == CAD_SPLIT_LINES)
        ok = cad_convert(app.sel, "segments", 96);
    else
        for (int i = 0; i < selection_count(); i++) {
            Json *o = selected_at(i);
            if (cad_selected(o) && cad_convert(o,
                                               cmd == CAD_LINE_ARC ? "flip"
                                               : cmd == CAD_CLOSE  ? "close"
                                                                   : "simplify",
                                               0))
                ok = true;
        }
    if (ok)
        changed(true);
    else
        notice(
            L"Select a compatible CAD shape. Joining needs open lines or polylines with matching endpoints.");
    return true;
}
